import 'package:flutter/foundation.dart';

import '../bridge/link/flow_model.dart' show ConflictDto;
import '../bridge/link/model.dart' as dto;
import '../design/status.dart';

/// Everything the screens know about the daemon, immutable (app-shell spec,
/// App state). Built by `AppController` from the link's events.
@immutable
class AppState {
  const AppState({
    required this.connection,
    this.status,
    this.session,
    this.games = const [],
    this.recent = const [],
    this.liveTransfers = const {},
    this.device,
    this.players = const [],
    this.conflicts = const [],
    this.conflictsError,
    this.loaded = false,
  });

  /// Before the first answer: connecting, nothing cached.
  factory AppState.initial() =>
      const AppState(connection: dto.ConnectionState.connecting());

  final dto.ConnectionState connection;
  final dto.StatusDto? status;
  final dto.SessionDto? session;
  final List<dto.GameEntry> games;
  final List<dto.RecentDto> recent;

  /// "emulator/game" keys with progress since the last non-syncing status.
  final Set<String> liveTransfers;
  final String? device;
  final List<String> players;

  /// Every conflicted stream; fetched on the snapshot and when the status
  /// count changes.
  final List<ConflictDto> conflicts;

  /// Why the last conflicts fetch failed; null when it worked. The last list
  /// stays while this is set.
  final dto.ConnectionState? conflictsError;

  /// True once a snapshot has arrived.
  final bool loaded;

  /// The daemon's state as the design system's status; null until known.
  LsStatus? get lsStatus {
    final s = status;
    return s == null ? null : LsStatus.values.byName(s.state.name);
  }

  bool get online => connection is dto.ConnectionState_Online;

  bool get notSetUp => status?.error == dto.ErrorKindDto.notSetUp;

  /// A session is active and everything is synced: the hero shows the playing
  /// line. Any other status keeps its own headline.
  bool get playing => session != null && lsStatus == LsStatus.synced;

  /// The status a game card shows (V-SHELL-4): a live transfer for this game
  /// wins; then a conflict on one of its streams (attention); otherwise the
  /// global offline, paused or error; otherwise synced. Scanning and the
  /// global attention (leases) show synced here and the hero carries them.
  LsStatus cardStatus(dto.GameEntry game) {
    final id = '${game.emulator}/${game.key}'.toLowerCase();
    if (liveTransfers.any((k) => k.toLowerCase() == id)) {
      return LsStatus.syncing;
    }
    final emu = game.emulator.toLowerCase();
    final key = game.key.toLowerCase();
    if (conflicts.any(
      (c) => c.emulator.toLowerCase() == emu && c.game.toLowerCase() == key,
    )) {
      return LsStatus.attention;
    }
    final global = lsStatus;
    return switch (global) {
      LsStatus.offline || LsStatus.paused || LsStatus.error => global!,
      _ => LsStatus.synced,
    };
  }

  /// [clearSession] sets the session to null (a null argument means "keep").
  AppState copyWith({
    dto.ConnectionState? connection,
    dto.StatusDto? status,
    dto.SessionDto? session,
    bool clearSession = false,
    List<dto.GameEntry>? games,
    List<dto.RecentDto>? recent,
    Set<String>? liveTransfers,
    String? device,
    List<String>? players,
    List<ConflictDto>? conflicts,
    dto.ConnectionState? conflictsError,
    bool clearConflictsError = false,
    bool? loaded,
  }) => AppState(
    connection: connection ?? this.connection,
    status: status ?? this.status,
    session: clearSession ? null : (session ?? this.session),
    games: games ?? this.games,
    recent: recent ?? this.recent,
    liveTransfers: liveTransfers ?? this.liveTransfers,
    device: device ?? this.device,
    players: players ?? this.players,
    conflicts: conflicts ?? this.conflicts,
    conflictsError: clearConflictsError
        ? null
        : (conflictsError ?? this.conflictsError),
    loaded: loaded ?? this.loaded,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is AppState &&
          connection == other.connection &&
          status == other.status &&
          session == other.session &&
          listEquals(games, other.games) &&
          listEquals(recent, other.recent) &&
          setEquals(liveTransfers, other.liveTransfers) &&
          device == other.device &&
          listEquals(players, other.players) &&
          listEquals(conflicts, other.conflicts) &&
          conflictsError == other.conflictsError &&
          loaded == other.loaded;

  @override
  int get hashCode => Object.hash(
    connection,
    status,
    session,
    Object.hashAll(games),
    Object.hashAll(recent),
    Object.hashAllUnordered(liveTransfers),
    device,
    Object.hashAll(players),
    Object.hashAll(conflicts),
    conflictsError,
    loaded,
  );
}
