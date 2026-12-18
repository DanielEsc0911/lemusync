import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/flow_model.dart';
import '../../bridge/link/model.dart' as dto;

/// Runs one restore of a game and holds what the screen shows: busy, the
/// result of the last run. Calls only `DaemonLink.restore`; the daemon backs
/// up the current save first (sync-model).
class RestoreController extends ChangeNotifier {
  RestoreController(this._link, {required this.emulator, required this.game});

  final DaemonLink _link;
  final String emulator;
  final String game;

  bool _busy = false;
  String? _player;
  bool _disposed = false;
  CallResult<MovedDto>? _result;

  bool get busy => _busy;

  /// The player whose stream the last run touched.
  String? get player => _player;

  /// The last run's result; null before the first run or after [clear].
  CallResult<MovedDto>? get result => _result;

  /// The connection state of a failed run, else null.
  dto.ConnectionState? get error => switch (_result) {
    CallFailed(:final state) => state,
    _ => null,
  };

  bool get done => _result is CallOk<MovedDto>;

  /// Restores [what] (a `VersionDto.id`) of [player]'s stream. Ignored while
  /// another run is busy. True when it worked.
  Future<bool> restore(String player, String what) async {
    if (_busy) return false;
    _busy = true;
    _player = player;
    _result = null;
    notifyListeners();
    final r = await _link.restore(
      player: player,
      emulator: emulator,
      game: game,
      what: what,
    );
    _busy = false;
    _result = r;
    if (!_disposed) notifyListeners();
    return r is CallOk<MovedDto>;
  }

  void clear() {
    if (_result == null) return;
    _result = null;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
