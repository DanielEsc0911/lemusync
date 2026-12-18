import 'dart:async';

import 'package:flutter/foundation.dart';

import '../bridge/api/host.dart' as host;
import '../bridge/host/error.dart';

/// The profile ID sent to the Android host when registering a folder.
const androidEmulatorId = 'dolphin';

/// The emulator whose folder the first Android build applies saves to. The
/// first Android build supports Dolphin only (D64).
const androidEmulatorName = 'Dolphin';

/// The host calls behind a small interface so tests use a fake.
abstract class FoldersApi {
  Future<int> pending();
  Future<FoldersReport> apply();
}

/// The real calls (Android: the engine host, D63).
class HostFoldersApi implements FoldersApi {
  @override
  Future<int> pending() => host.foldersPending();

  @override
  Future<FoldersReport> apply() => host.foldersApply();
}

/// What an Apply ended as: a report or a host error. Never thrown.
sealed class ApplyOutcome {
  const ApplyOutcome();
}

class ApplyDone extends ApplyOutcome {
  const ApplyDone(this.report);
  final FoldersReport report;
}

class ApplyFailed extends ApplyOutcome {
  const ApplyFailed(this.error, {this.busy = false});
  final HostError error;

  /// Another Apply is already running.
  final bool busy;
}

/// Pending saves and Apply for the emulators' folders. Active only when
/// [enabled] (Android). Refreshed on start, resume and a new sync stamp; no
/// polling.
class FoldersController extends ChangeNotifier {
  FoldersController(this._api, {required this.enabled});

  final FoldersApi _api;
  final bool enabled;
  int _pending = 0;
  bool _applying = false;
  BigInt? _stamp;
  bool _disposed = false;
  int _generation = 0;
  HostError? _lastError;

  int get pending => _pending;
  bool get applying => _applying;

  /// The error of the last refresh, or null when it worked. The count keeps
  /// its last known value while this is set.
  HostError? get lastError => _lastError;

  /// Fetches the count. On a host error the last known count stays and
  /// [lastError] is set. An older answer never overwrites a newer one.
  Future<void> refresh() async {
    if (!enabled || _disposed) return;
    final gen = ++_generation;
    int? n;
    HostError? err;
    try {
      n = await _api.pending();
    } on HostError catch (e) {
      err = e;
    } on Object catch (e) {
      debugPrint('folders refresh failed: ${e.runtimeType}');
      err = HostError.config;
    }
    if (_disposed || gen != _generation) return;
    final changed = err != _lastError || (n != null && n != _pending);
    _lastError = err;
    if (n != null) _pending = n;
    if (changed) notifyListeners();
  }

  /// Called with the status' last sync time; refreshes when it changed.
  void onSyncStamp(BigInt? stamp) {
    if (stamp == _stamp) return;
    _stamp = stamp;
    unawaited(refresh());
  }

  /// Writes the pending saves into the emulators' folders.
  Future<ApplyOutcome> apply() async {
    if (_applying) return const ApplyFailed(HostError.config, busy: true);
    _applying = true;
    notifyListeners();
    try {
      final report = await _api.apply();
      await refresh();
      return ApplyDone(report);
    } on HostError catch (e) {
      return ApplyFailed(e);
    } on Object catch (e) {
      debugPrint('folders apply failed: ${e.runtimeType}');
      return const ApplyFailed(HostError.config);
    } finally {
      _applying = false;
      if (!_disposed) notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
