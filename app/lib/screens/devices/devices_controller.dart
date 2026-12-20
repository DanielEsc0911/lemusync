import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/devices_model.dart';
import '../../bridge/link/model.dart' as dto;

/// Loads the repo's devices. The screen decides when (on open, after an
/// action, when `last_sync_ms` changes); this holds the answer. A late answer
/// from an older load is dropped.
class DevicesController extends ChangeNotifier {
  DevicesController(this._link);

  final DaemonLink _link;
  CallResult<List<DeviceDto>>? _result;
  int _generation = 0;
  bool _loading = false;
  bool _disposed = false;

  /// The last answer, or null before the first one.
  CallResult<List<DeviceDto>>? get result => _result;
  bool get loading => _loading;

  /// The devices, this device first (the daemon sorts, this keeps it so).
  List<DeviceDto>? get devices => switch (_result) {
    CallOk(:final value) => [
      ...value.where((d) => d.thisDevice),
      ...value.where((d) => !d.thisDevice),
    ],
    _ => null,
  };

  /// The failure's code (never its raw message), or null.
  String? get error => switch (_result) {
    CallFailed(:final state) => switch (state) {
      dto.ConnectionState_Failed(:final code) => code,
      dto.ConnectionState_NotRunning() => 'not_running',
      _ => 'unavailable',
    },
    _ => null,
  };

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  Future<void> load() async {
    if (_disposed) return;
    final gen = ++_generation;
    _loading = true;
    notifyListeners();
    final r = await _link.devices();
    if (_disposed || gen != _generation) return;
    _result = r;
    _loading = false;
    notifyListeners();
  }
}

/// The name of a session's game: from the games the app has (the stream is
/// `emulator/game`), else the key. Game keys are lowercase by spec; the match
/// still tolerates ASCII case.
String gameName(List<dto.GameEntry> games, DeviceSessionDto s) {
  final emulator = s.stream.split('/').first.toLowerCase();
  final key = s.game.toLowerCase();
  for (final g in games) {
    if (g.emulator.toLowerCase() == emulator && g.key.toLowerCase() == key) {
      return g.name ?? g.key;
    }
  }
  return s.game;
}
