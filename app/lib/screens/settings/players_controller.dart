import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/model.dart' as dto;

/// State and calls of Settings > Players. The list itself is the app state's
/// (`AppState.players`); this adds a player and remembers the ones added since
/// the last snapshot so the list shows them at once.
class PlayersController extends ChangeNotifier {
  PlayersController(this._link);

  final DaemonLink _link;
  final List<String> _added = [];
  dto.ConnectionState? _error;
  bool _busy = false;
  bool _disposed = false;

  List<String> get added => List.unmodifiable(_added);
  dto.ConnectionState? get error => _error;
  bool get busy => _busy;

  /// [known] plus the players added here, without repeats, in order.
  List<String> merged(List<String> known) {
    // Once the snapshot has a name, it is the app state's: forget our copy.
    _added.removeWhere(known.contains);
    return [
      ...known,
      for (final a in _added)
        if (!known.contains(a)) a,
    ];
  }

  /// Adds [raw] (trimmed). Returns true when it was added; errors are values.
  Future<bool> add(String raw, List<String> known) async {
    final name = raw.trim();
    if (_busy || name.isEmpty) return false;
    if (merged(known).contains(name)) return true;
    _busy = true;
    _error = null;
    notifyListeners();
    CallResult<void> r;
    try {
      r = await _link.playersAdd(name);
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    _busy = false;
    final ok = r is CallOk<void>;
    if (ok) {
      _added.add(name);
    } else if (r is CallFailed<void>) {
      _error = r.state;
    }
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
