import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/activity_model.dart';

/// The Activity list and its filter. Fetches on demand only (open, filter,
/// retry, a changed `last_sync_ms`: the screen decides), never polls. A stale
/// answer (a newer fetch started) is dropped; a failed fetch keeps the last
/// good list so a flaky link never blanks the screen.
class ActivityController extends ChangeNotifier {
  ActivityController(this._link);

  final DaemonLink _link;
  ActivityKindDto? _filter;
  CallResult<List<ActivityEntryDto>>? _result;
  bool _loading = false;
  int _generation = 0;
  bool _disposed = false;

  /// The kind shown; null is All.
  ActivityKindDto? get filter => _filter;

  /// The last answer; null until the first one arrives.
  CallResult<List<ActivityEntryDto>>? get result => _result;
  bool get loading => _loading;

  Future<void> setFilter(ActivityKindDto? kind) {
    _filter = kind;
    notifyListeners();
    return load();
  }

  Future<void> load() async {
    final gen = ++_generation;
    _loading = true;
    final r = await _link.activity(kind: _filter);
    if (_disposed || gen != _generation) return;
    _loading = false;
    final keep = r is CallFailed && _result is CallOk;
    if (!keep) _result = r;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
