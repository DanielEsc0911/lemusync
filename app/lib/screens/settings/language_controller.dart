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
  bool _busy = false;
  bool _disposed = false;

  UiLanguage get current => _current;
  dto.ConnectionState? get error => _error;
  bool get busy => _busy;

  /// Reads the stored choice; a failed or unknown read means `system`.
  Future<void> load() async {
    try {
      final r = await _app.link.configGet('ui.language');
      if (r is CallOk<ConfigValueDto> && !_disposed) {
        final v = r.value.decoded();
        _current = UiLanguage.values.firstWhere(
          (l) => l.name == v,
          orElse: () => UiLanguage.system,
        );
        notifyListeners();
      }
    } on Object {
      // Keep the default; errors on read are not shown.
    }
  }

  Future<void> choose(UiLanguage language) async {
    if (_busy) return;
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
