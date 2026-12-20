import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/config_model.dart' show ConfigValueDto;
import '../../bridge/link/model.dart' as dto;
import '../../bridge/link/setup_model.dart' show InstallDto, ScanDto;

/// State and calls of Settings > Emulators: the scan result, the grants, and
/// the per-emulator `root` and `game_dirs` overrides. Every change is followed
/// by a re-scan so the page shows what the daemon now resolves. Errors are
/// values (the daemon's code); nothing throws.
class EmulatorsController extends ChangeNotifier {
  EmulatorsController(this._link);

  final DaemonLink _link;
  List<InstallDto> _installs = const [];
  List<String> _grants = const [];
  final Map<String, String?> _roots = {};
  final Map<String, List<String>> _gameDirs = {};
  dto.ConnectionState? _error;
  bool _loaded = false;
  bool _busy = false;
  bool _disposed = false;

  List<InstallDto> get installs => _installs;
  List<String> get grants => _grants;
  dto.ConnectionState? get error => _error;
  bool get loaded => _loaded;
  bool get busy => _busy;

  /// The `emulators.<id>.root` override, or null when unset.
  String? rootOf(String id) => _roots[id];

  /// The `emulators.<id>.game_dirs`, empty when unset.
  List<String> gameDirsOf(String id) => _gameDirs[id] ?? const [];

  static const _bridge = CallFailed<Never>(
    dto.ConnectionState.failed(code: 'bridge', message: ''),
  );

  Future<CallResult<T>> _guard<T>(Future<CallResult<T>> Function() f) async {
    try {
      return await f();
    } on Object {
      return _bridge;
    }
  }

  /// Scans, then reads the grants and each install's overrides.
  Future<void> load() async {
    _error = null;
    final scan = await _guard(_link.scan);
    final grants = await _guard(() => _link.configGet('grants'));
    switch (scan) {
      case CallOk<ScanDto>(:final value):
        _installs = value.installs;
      case CallFailed<ScanDto>(:final state):
        _error = state;
    }
    if (grants case CallOk<ConfigValueDto>(:final value)) {
      _grants = _strings(value.decoded());
    }
    for (final i in _installs) {
      final root = await _guard(
        () => _link.configGet('emulators.${i.emulator}.root'),
      );
      _roots[i.emulator] = root is CallOk<ConfigValueDto>
          ? switch (root.value.decoded()) {
              final String s when s.isNotEmpty => s,
              _ => null,
            }
          : null;
      final dirs = await _guard(
        () => _link.configGet('emulators.${i.emulator}.game_dirs'),
      );
      _gameDirs[i.emulator] = dirs is CallOk<ConfigValueDto>
          ? _strings(dirs.value.decoded())
          : const [];
    }
    _loaded = true;
    notifyListeners();
  }

  static List<String> _strings(Object? v) => switch (v) {
    final List<Object?> l => [
      for (final e in l)
        if (e is String) e,
    ],
    final String s when s.isNotEmpty => [s],
    _ => const [],
  };

  /// Sets `emulators.<id>.root`; true when saved. The daemon validates.
  Future<bool> setRoot(String id, String path) =>
      _write(() => _link.configSet('emulators.$id.root', [path.trim()]));

  /// Removes the override (back to the detected folder).
  Future<bool> clearRoot(String id) =>
      _write(() => _link.configUnset('emulators.$id.root'));

  /// Adds an extra game folder.
  Future<bool> addGameDir(String id, String path) {
    final p = path.trim();
    final dirs = gameDirsOf(id);
    if (dirs.contains(p)) return Future.value(true);
    return _write(
      () => _link.configSet('emulators.$id.game_dirs', [...dirs, p]),
    );
  }

  /// Removes one extra game folder.
  Future<bool> removeGameDir(String id, String path) {
    final rest = [
      for (final d in gameDirsOf(id))
        if (d != path) d,
    ];
    return _write(
      () => rest.isEmpty
          ? _link.configUnset('emulators.$id.game_dirs')
          : _link.configSet('emulators.$id.game_dirs', rest),
    );
  }

  /// Grants [path]. The page asks the user first (B2); this only runs after
  /// a yes. Re-scans on success.
  Future<bool> grant(String path) => _write(() async {
    final r = await _link.grantAdd(path);
    return switch (r) {
      CallOk() => const CallOk<void>(null),
      CallFailed(:final state) => CallFailed<void>(state),
    };
  });

  Future<bool> _write(Future<CallResult<void>> Function() call) async {
    if (_busy) return false;
    _busy = true;
    _error = null;
    notifyListeners();
    final r = await _guard(call);
    var ok = false;
    switch (r) {
      case CallOk():
        ok = true;
      case CallFailed(:final state):
        _error = state;
    }
    _busy = false;
    if (ok) {
      await load();
    } else {
      notifyListeners();
    }
    return ok;
  }

  @override
  void notifyListeners() {
    if (!_disposed) super.notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
