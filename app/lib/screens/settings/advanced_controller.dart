import 'package:flutter/foundation.dart';

import '../../app/app_controller.dart';
import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../bridge/link/config_model.dart'
    show ConfigEntryDto, ConfigValueDto;
import '../../bridge/link/model.dart' as dto;

/// State and calls of Settings > Advanced: the read-only list of every config
/// value, the theme selector (applies live) and the two sync settings (the
/// page confirms those first). Errors are values.
class AdvancedController extends ChangeNotifier {
  AdvancedController(this._app);

  static const themes = ['system', 'light', 'dark', 'hc-light', 'hc-dark'];
  static const policies = ['ask', 'newest'];
  static const ttlMin = 120;
  static const ttlMax = 86400;

  final AppController _app;
  final Map<String, ConfigValueDto> _values = {};
  dto.ConnectionState? _error;
  dto.ConnectionState? _loadError;
  bool _loaded = false;
  bool _busy = false;
  bool _disposed = false;

  dto.ConnectionState? get error => _error;
  dto.ConnectionState? get loadError => _loadError;
  bool get loaded => _loaded;
  bool get busy => _busy;

  /// Every value, sorted by key, decoded for display.
  List<(String, String)> get entries {
    final keys = _values.keys.toList()..sort();
    return [for (final k in keys) (k, _show(_values[k]!))];
  }

  static String _show(ConfigValueDto v) => switch (v.decoded()) {
    null => v.json,
    final List<Object?> l => l.join(', '),
    final Object o => '$o',
  };

  String? _string(String key) {
    final v = _values[key]?.decoded();
    return v is String ? v : null;
  }

  /// `art.download` is `true`; unset and `false` both read as off.
  bool get artDownload => _values['art.download']?.decoded() == true;

  String get theme => _string('ui.theme') ?? 'system';
  String get conflictPolicy => _string('conflict_policy') ?? 'ask';
  String get ttl {
    final v = _values['leases.ttl_secs']?.decoded();
    return v == null ? '300' : '$v';
  }

  /// The lease lifetime in [raw] when it is a whole number in range.
  static int? parseTtl(String raw) {
    final n = int.tryParse(raw.trim());
    return n != null && n >= ttlMin && n <= ttlMax ? n : null;
  }

  Future<CallResult<T>> _guard<T>(Future<CallResult<T>> Function() f) async {
    try {
      return await f();
    } on Object {
      return const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
  }

  Future<void> load() async {
    _loadError = null;
    notifyListeners();
    final r = await _guard(_app.link.configList);
    switch (r) {
      case CallOk<List<ConfigEntryDto>>(:final value):
        _values
          ..clear()
          ..addEntries(value.map((e) => MapEntry(e.key, e.value)));
        _loaded = true;
      case CallFailed(:final state):
        _loadError = state;
    }
    notifyListeners();
  }

  /// Writes `ui.theme`, then applies it live. No confirmation (not
  /// destructive).
  Future<bool> setTheme(String value) async {
    final ok = await _set('ui.theme', value);
    if (ok) await _app.refreshUiConfig();
    return ok;
  }

  /// Writes `leases.ttl_secs`; false (with no call) when out of range.
  Future<bool> setTtl(String raw) async {
    final n = parseTtl(raw);
    if (n == null) return false;
    return _set('leases.ttl_secs', '$n');
  }

  Future<bool> setArtDownload(bool on) => _set('art.download', '$on');

  Future<bool> setConflictPolicy(String value) =>
      _set('conflict_policy', value);

  Future<bool> _set(String key, String value) async {
    if (_busy) return false;
    _busy = true;
    _error = null;
    notifyListeners();
    final r = await _guard(() => _app.link.configSet(key, [value]));
    var ok = false;
    switch (r) {
      case CallOk():
        ok = true;
        final fresh = await _guard(() => _app.link.configGet(key));
        if (fresh case CallOk<ConfigValueDto>(:final value)) {
          _values[key] = value;
        }
      case CallFailed(:final state):
        _error = state;
    }
    _busy = false;
    notifyListeners();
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
