import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/activity_model.dart';
import '../../bridge/link/model.dart' as dto;

/// The Activity list and its filter. Fetches on demand only (open, filter,
/// retry, a changed `last_sync_ms`, coming back online: the screen decides),
/// never polls. A stale answer (a newer fetch started) is dropped. A failed
/// fetch keeps the last good list so a flaky link never blanks the screen;
/// [refreshFailure] then carries its code so the screen can say so.
class ActivityController extends ChangeNotifier {
  ActivityController(this._link);

  final DaemonLink _link;
  ActivityKindDto? _filter;
  CallResult<List<ActivityEntryDto>>? _result;
  bool _loading = false;
  String? _refreshFailure;
  int _generation = 0;
  bool _disposed = false;

  /// The kind shown; null is All.
  ActivityKindDto? get filter => _filter;

  /// The last good answer (or the first failure); null until one arrives.
  CallResult<List<ActivityEntryDto>>? get result => _result;

  /// A fetch is in flight; the previous [result] may still be on screen.
  bool get loading => _loading;

  /// The code of a failed fetch whose answer was dropped for the list still
  /// shown; null when the last fetch succeeded or nothing is shown yet.
  String? get refreshFailure => _refreshFailure;

  Future<void> setFilter(ActivityKindDto? kind) {
    if (_disposed) return Future.value();
    _filter = kind;
    return load();
  }

  Future<void> load() async {
    if (_disposed) return;
    final gen = ++_generation;
    _loading = true;
    notifyListeners();
    final r = await _link.activity(kind: _filter);
    if (_disposed || gen != _generation) return;
    _loading = false;
    if (r is CallFailed<List<ActivityEntryDto>> &&
        _result is CallOk<List<ActivityEntryDto>>) {
      final s = r.state;
      _refreshFailure = s is dto.ConnectionState_Failed
          ? s.code
          : 'unavailable';
    } else {
      _refreshFailure = null;
      _result = r;
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
