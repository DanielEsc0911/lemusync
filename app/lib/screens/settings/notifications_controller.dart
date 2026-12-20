import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/config_model.dart' show ConfigValueDto;
import '../../bridge/link/model.dart' as dto;

/// The master switch and the classes the daemon gates, as `notifications.<key>`
/// suffixes. `synced` is left out: the daemon sends no synced notice yet, so
/// its switch would do nothing (F2).
const notificationMaster = 'enabled';
const notificationClasses = [
  'conflict_detected',
  'lease_warning',
  'remote_newer',
];

/// State and calls of Settings > Notifications: reads and writes the
/// `notifications.*` bools shown. Nothing is on or off until all are read.
class NotificationsController extends ChangeNotifier {
  NotificationsController(this._link);

  final DaemonLink _link;
  final Map<String, bool> _values = {};
  dto.ConnectionState? _error;
  dto.ConnectionState? _loadError;
  bool _loaded = false;
  bool _busy = false;
  bool _disposed = false;

  dto.ConnectionState? get error => _error;
  dto.ConnectionState? get loadError => _loadError;

  /// True once every key has been read.
  bool get loaded => _loaded;
  bool get busy => _busy;

  /// The value of a key; only meaningful when [loaded].
  bool value(String key) => _values[key] ?? false;

  /// Class toggles work only while the master switch is on.
  bool get classesEnabled => _loaded && value(notificationMaster);

  Future<CallResult<ConfigValueDto>> _get(String key) async {
    try {
      return await _link.configGet('notifications.$key');
    } on Object {
      return const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
  }

  Future<void> load() async {
    _loadError = null;
    _loaded = false;
    notifyListeners();
    final read = <String, bool>{};
    for (final key in [notificationMaster, ...notificationClasses]) {
      final r = await _get(key);
      switch (r) {
        case CallOk<ConfigValueDto>(:final value):
          final v = value.decoded();
          if (v is! bool) {
            _loadError = const dto.ConnectionState.failed(
              code: 'config',
              message: '',
            );
          } else {
            read[key] = v;
          }
        case CallFailed(:final state):
          _loadError = state;
      }
      if (_loadError != null) break;
    }
    if (_loadError == null) {
      _values
        ..clear()
        ..addAll(read);
      _loaded = true;
    }
    notifyListeners();
  }

  /// Flips [key]; the new value shows at once and goes back if the write fails.
  Future<void> toggle(String key) async {
    if (_busy || !_loaded) return;
    if (key != notificationMaster && !classesEnabled) return;
    final next = !value(key);
    _busy = true;
    _error = null;
    _values[key] = next;
    notifyListeners();
    CallResult<void> r;
    try {
      r = await _link.configSet('notifications.$key', ['$next']);
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    _busy = false;
    if (r case CallFailed(:final state)) {
      _values[key] = !next;
      _error = state;
    }
    notifyListeners();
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
