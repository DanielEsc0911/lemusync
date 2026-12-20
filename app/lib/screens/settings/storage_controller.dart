import 'package:flutter/foundation.dart';

import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../app/daemon_link.dart';
import '../../bridge/link/config_model.dart' show ConfigValueDto;
import '../../bridge/link/doctor_model.dart' show HealthCheckDto;
import '../../bridge/link/model.dart' as dto;

/// The fields of the `backend` table that are safe to show, in display order.
/// An allowlist on purpose: the app never shows or asks for anything else, so
/// a secret (or an account id) that ever reached the config value stays
/// invisible (B2).
const storageShownFields = ['endpoint', 'bucket', 'region', 'root', 'path'];

/// The configured backend: its kind and the non-secret fields it has.
class BackendInfo {
  const BackendInfo({required this.kind, required this.fields});

  /// `s3`, `gdrive`, `fs` or anything a later build adds.
  final String kind;

  /// Field name to value, only the allowlisted ones that are present.
  final Map<String, String> fields;

  /// Reads the decoded `config get backend` value; null when it is not a
  /// table with a `kind` (no storage set up).
  static BackendInfo? from(Object? decoded) {
    if (decoded is! Map) return null;
    final kind = decoded['kind'];
    if (kind is! String || kind.isEmpty) return null;
    return BackendInfo(
      kind: kind,
      fields: {
        for (final f in storageShownFields)
          if (decoded[f] is String && (decoded[f] as String).isNotEmpty)
            f: decoded[f] as String,
      },
    );
  }
}

/// State and calls of Settings > Storage: shows the current backend (read
/// only: `backend.*` belongs to `backend add`) and probes it with the
/// daemon's doctor. Errors are values.
class StorageController extends ChangeNotifier {
  StorageController(this._link);

  final DaemonLink _link;
  BackendInfo? _info;
  dto.ConnectionState? _loadError;
  bool _loaded = false;
  bool _probing = false;
  List<HealthCheckDto>? _checks;
  dto.ConnectionState? _probeError;
  bool _disposed = false;

  /// Null when no storage is set up (or not loaded yet, see [loaded]).
  BackendInfo? get info => _info;
  dto.ConnectionState? get loadError => _loadError;
  bool get loaded => _loaded;
  bool get probing => _probing;

  /// The storage checks of the last probe; null before the first one.
  List<HealthCheckDto>? get checks => _checks;

  /// The probe call itself failed (daemon answered with an error).
  dto.ConnectionState? get probeError => _probeError;

  /// True when the last probe ran and every storage check passed.
  bool get healthy =>
      _checks != null && _checks!.isNotEmpty && _checks!.every((c) => c.ok);

  /// The first failed check as a coded failure, so the page picks the
  /// localized text by code. A check skipped because another one failed is
  /// not a cause. Null when nothing failed.
  dto.ConnectionState? get failure {
    if (_probeError != null) return _probeError;
    for (final c in _checks ?? const <HealthCheckDto>[]) {
      if (!c.ok && c.code != 'skipped') {
        return dto.ConnectionState.failed(
          code: c.code ?? 'backend',
          message: '',
        );
      }
    }
    return null;
  }

  /// Reads the backend, then probes it once so health shows on open.
  Future<void> load() async {
    _loadError = null;
    _loaded = false;
    notifyListeners();
    CallResult<ConfigValueDto> r;
    try {
      r = await _link.configGet('backend');
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    switch (r) {
      case CallOk<ConfigValueDto>(:final value):
        _info = BackendInfo.from(value.decoded());
        _loaded = true;
      case CallFailed(:final state):
        _loadError = state;
    }
    notifyListeners();
    if (_info != null) await probe();
  }

  /// Runs the daemon's doctor and keeps the storage checks.
  Future<void> probe() async {
    if (_probing) return;
    _probing = true;
    _probeError = null;
    notifyListeners();
    CallResult<List<HealthCheckDto>> r;
    try {
      r = await _link.doctor();
    } on Object {
      r = const CallFailed(
        dto.ConnectionState.failed(code: 'bridge', message: ''),
      );
    }
    _probing = false;
    switch (r) {
      case CallOk<List<HealthCheckDto>>(:final value):
        _checks = value;
      case CallFailed(:final state):
        _checks = null;
        _probeError = state;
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
