import 'package:flutter/foundation.dart';

import '../../app/app_controller.dart';
import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../bridge/link/config_model.dart' show ConfigValueDto;
import '../../bridge/link/model.dart' as dto;

/// The values of `ui.language`.
enum UiLanguage { system, en, es }

/// State and calls of Settings > Language: reads and writes `ui.language`,
/// then asks the app to apply it live (`refreshUiConfig`).
class LanguageController extends ChangeNotifier {
  LanguageController(this._app);

  final AppController _app;
  UiLanguage _current = UiLanguage.system;
  dto.ConnectionState? _error;
  dto.ConnectionState? _loadError;
  bool _loaded = false;
  bool _busy = false;
  bool _disposed = false;

  UiLanguage get current => _current;
  dto.ConnectionState? get error => _error;
  dto.ConnectionState? get loadError => _loadError;

  /// True once the stored choice has been read.
  bool get loaded => _loaded;
  bool get busy => _busy;

  /// Reads the stored choice. Until it finishes (or when it fails) nothing
  /// is selected and the page does not pretend the answer is `system`.
  Future<void> load() async {
    _loadError = null;
    _loaded = false;
    notifyListeners();
    CallResult<ConfigValueDto> r;
    try {
      r = await _app.link.configGet('ui.language');
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    switch (r) {
      case CallOk<ConfigValueDto>(:final value):
        final v = value.decoded();
        _current = UiLanguage.values.firstWhere(
          (l) => l.name == v,
          orElse: () => UiLanguage.system,
        );
        _loaded = true;
      case CallFailed(:final state):
        _loadError = state;
    }
    notifyListeners();
  }

  Future<void> choose(UiLanguage language) async {
    if (_busy || !_loaded) return;
    _busy = true;
    _error = null;
    notifyListeners();
    CallResult<void> r;
    try {
      r = await _app.link.configSet('ui.language', [language.name]);
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    _busy = false;
    switch (r) {
      case CallOk():
        _current = language;
        await _app.refreshUiConfig();
      case CallFailed(:final state):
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
