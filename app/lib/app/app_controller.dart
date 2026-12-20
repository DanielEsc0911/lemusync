import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart' show Locale, ThemeMode;

import '../bridge/link/calls.dart';
import '../bridge/link/config_model.dart' show ConfigValueDto;
import '../bridge/link/flow_model.dart' show ConflictDto;
import '../bridge/link/model.dart' as dto;
import '../design/ls_theme.dart';
import 'app_state.dart';
import 'call_result.dart';
import 'config_value.dart';
import 'daemon_link.dart';
import 'play_session.dart';

/// What the app root reads: theme and language from config. Value equality,
/// so a listener fires only when one of them really changed.
@immutable
class UiSettings {
  const UiSettings({this.theme = lsThemeSystem, this.locale});

  final LsThemeSetting theme;

  /// Null follows the platform.
  final Locale? locale;

  UiSettings copyWith({LsThemeSetting? theme, Locale? Function()? locale}) =>
      UiSettings(
        theme: theme ?? this.theme,
        locale: locale != null ? locale() : this.locale,
      );

  @override
  bool operator ==(Object other) =>
      other is UiSettings && other.theme == theme && other.locale == locale;

  @override
  int get hashCode => Object.hash(theme, locale);
}

/// Holds the live [AppState], fed by the daemon link (app-shell spec, App
/// state). Never throws to the UI; notifies only when the state changed.
class AppController extends ChangeNotifier {
  AppController(this._link);

  final DaemonLink _link;

  /// The link, for flows that make their own calls (setup).
  DaemonLink get link => _link;
  AppState _state = AppState.initial();
  StreamSubscription<dto.LinkEvent>? _sub;
  bool _disposed = false;
  int _conflictsGeneration = 0;

  AppState get state => _state;

  int _uiGeneration = 0;

  /// `ui.theme` and `ui.language`, as their own listenable so the app root
  /// rebuilds only when one of them changes (F2), not on every status event.
  final ValueNotifier<UiSettings> uiSettings = ValueNotifier(
    const UiSettings(),
  );

  /// `ui.theme` as a mode; `system` follows the platform.
  ThemeMode get themeMode => uiSettings.value.theme.mode;

  /// True for `hc-light` and `hc-dark`.
  bool get highContrast => uiSettings.value.theme.highContrast;

  /// `ui.language` as a locale; null (`system`) follows the platform.
  Locale? get locale => uiSettings.value.locale;

  /// Reads `ui.theme` and `ui.language` again (on connect, resume, and after
  /// Settings writes one). A successful read of an absent or unknown value
  /// means `system`; a failed read keeps what was applied. Never throws.
  Future<void> refreshUiConfig() async {
    final gen = ++_uiGeneration;
    final theme = await _readUi('ui.theme');
    final lang = await _readUi('ui.language');
    if (_disposed || gen != _uiGeneration) return;
    final cur = uiSettings.value;
    uiSettings.value = UiSettings(
      theme: theme.ok ? lsThemeSetting(theme.value) : cur.theme,
      locale: lang.ok
          ? switch (lang.value) {
              'en' => const Locale('en'),
              'es' => const Locale('es'),
              _ => null,
            }
          : cur.locale,
    );
  }

  Future<({bool ok, Object? value})> _readUi(String key) async {
    try {
      final r = await _link.configGet(key);
      return r is CallOk<ConfigValueDto>
          ? (ok: true, value: r.value.decoded())
          : (ok: false, value: null);
    } on Object {
      return (ok: false, value: null);
    }
  }

  PlayController? _play;
  bool _playResultSeen = false;

  /// The last play session that ended, until the user dismisses it: its
  /// result must never vanish with the sheet. Null while one runs.
  PlayController? get finishedPlay {
    final p = _play;
    return p != null && p.finished && !p.sheetOpen && !_playResultSeen
        ? p
        : null;
  }

  /// The user has seen (or dismissed) the finished play's result.
  void dismissPlayResult() {
    if (_playResultSeen || _play == null) return;
    _playResultSeen = true;
    notifyListeners();
  }

  /// The play session that runs now, or null. One at a time.
  PlayController? get activePlay => (_play?.finished ?? true) ? null : _play;

  /// Starts a play session, or returns the one already running for the same
  /// game (a second tap reuses it). Null when another game's session runs:
  /// the daemon owns one session, so the app never starts a second.
  PlayController? startPlay({
    required String player,
    required String emulator,
    required String game,
    String? name,
  }) {
    if (_disposed) return null;
    final running = activePlay;
    if (running != null) return running.isFor(emulator, game) ? running : null;
    _play?.dispose();
    _playResultSeen = false;
    final p = PlayController(
      _link.play(player: player, emulator: emulator, game: game),
      player: player,
      emulator: emulator,
      game: game,
      name: name,
    );
    p.addListener(() {
      if (p.finished && !_disposed) notifyListeners();
    });
    p.start();
    return _play = p;
  }

  /// Starts listening to the link's events. Calling it twice does nothing.
  void start() {
    if (_sub != null || _disposed) return;
    _sub = _link.events().listen(
      _apply,
      // A broken stream is "not running", never an exception for the UI.
      onError: (Object _) => _set(
        _state.copyWith(connection: const dto.ConnectionState.notRunning()),
      ),
    );
  }

  /// Asks the daemon to sync now. A failing bridge call reads as
  /// [SyncNow.notRunning], never as an exception.
  Future<SyncNow> syncNow() async {
    try {
      return await _link.syncNow();
    } on Object {
      return const SyncNow.notRunning();
    }
  }

  /// Fetches the snapshot and the games again (app resume, Retry). A failing
  /// bridge call reads as "not running" and keeps the last known state.
  Future<void> refresh() async {
    if (_disposed) return;
    try {
      final snap = await _link.snapshot();
      _apply(dto.LinkEvent.snapshot(snap));
      final games = await _link.games();
      if (games != null) _apply(dto.LinkEvent.games(games));
    } on Object {
      _set(_state.copyWith(connection: const dto.ConnectionState.notRunning()));
    }
  }

  /// Fetches the conflicts again (after a resolve). Without conflicts in the
  /// status there is nothing to fetch. A failed fetch keeps the last list and sets
  /// `conflictsError`, never throwing; a stale answer (a newer fetch started) is dropped.
  Future<void> refreshConflicts() async {
    final gen = ++_conflictsGeneration;
    if ((_state.status?.conflicts ?? 0) == 0) {
      _set(_state.copyWith(conflicts: const [], clearConflictsError: true));
      return;
    }
    CallResult<List<ConflictDto>> r;
    try {
      r = await _link.conflicts();
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    if (_disposed || gen != _conflictsGeneration) return;
    switch (r) {
      case CallOk(:final value):
        _set(_state.copyWith(conflicts: value, clearConflictsError: true));
      case CallFailed(:final state):
        _set(_state.copyWith(conflictsError: state));
    }
  }

  void _apply(dto.LinkEvent event) {
    final before = _state.status;
    _applyEvent(event);
    final now = _state.status;
    final fresh = event is dto.LinkEvent_Snapshot;
    if (fresh && _state.online) unawaited(refreshUiConfig());
    // Refetch on a snapshot, a changed count, or a finished sync while
    // conflicts exist (one may be resolved elsewhere and another new).
    if (now != null &&
        (fresh ||
            now.conflicts != before?.conflicts ||
            (now.conflicts > 0 && now.lastSyncMs != before?.lastSyncMs))) {
      unawaited(refreshConflicts());
    }
  }

  void _applyEvent(dto.LinkEvent event) {
    final s = _state;
    _set(switch (event) {
      dto.LinkEvent_Snapshot(:final field0) => s.copyWith(
        connection: field0.connection,
        status: field0.status,
        session: field0.session,
        clearSession: field0.session == null,
        device: field0.device,
        players: field0.players,
        liveTransfers: const {},
        loaded: true,
      ),
      dto.LinkEvent_Games(:final field0) => s.copyWith(
        games: field0.games,
        recent: field0.recent,
      ),
      dto.LinkEvent_Status(:final field0) => s.copyWith(
        status: field0,
        liveTransfers: field0.state == dto.StateDto.syncing
            ? s.liveTransfers
            : const {},
      ),
      dto.LinkEvent_Session(:final field0) => s.copyWith(
        session: field0,
        clearSession: field0 == null,
      ),
      dto.LinkEvent_Progress(:final field0) => s.copyWith(
        liveTransfers: {
          ...s.liveTransfers,
          '${field0.emulator}/${field0.game}',
        },
      ),
      // Stale status and games stay; the UI labels them.
      dto.LinkEvent_Connection(:final field0) => s.copyWith(connection: field0),
    });
  }

  void _set(AppState next) {
    if (_disposed || next == _state) return;
    _state = next;
    notifyListeners();
  }

  @override
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    unawaited(_sub?.cancel());
    _sub = null;
    _play?.dispose();
    uiSettings.dispose();
    super.dispose();
  }
}
