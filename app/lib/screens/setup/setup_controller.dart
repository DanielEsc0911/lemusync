import 'package:flutter/foundation.dart';

import '../../app/app_state.dart';
import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../app/folder_picker.dart';
import '../../bridge/link/calls.dart';
import '../../bridge/link/model.dart' as dto;
import '../../bridge/link/setup_model.dart';

/// The steps of first run, in order (navigation spec, First run).
enum SetupStep {
  welcome,
  storage,
  passphrase,
  recoveryKey,
  you,
  device,
  emulators,
  games,
  mapAccounts,
  sync,
}

/// Where the repo lives.
enum StorageKind { s3, local }

/// State and calls of the first-run flow (create). Secrets (the S3 secret key
/// and the passphrase) go straight into their call and are never stored. The
/// recovery key is held only until the user confirms they saved it.
class SetupController extends ChangeNotifier {
  SetupController(
    this._link,
    this._picker, {
    this.start = SetupStep.welcome,
    this._joining = false,
  });

  final DaemonLink _link;
  final FolderPicker _picker;

  /// Where the flow began (resuming starts after the steps the daemon says
  /// are done).
  final SetupStep start;

  bool _disposed = false;

  @override
  void notifyListeners() {
    if (!_disposed) super.notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  late SetupStep _step = start;
  SetupStep get step => _step;

  bool _joining;
  bool get joining => _joining;

  List<SetupStep> get _steps => joining
      ? const [
          SetupStep.welcome,
          SetupStep.storage,
          SetupStep.passphrase,
          SetupStep.device,
          SetupStep.emulators,
          SetupStep.mapAccounts,
          SetupStep.sync,
        ]
      : const [
          SetupStep.welcome,
          SetupStep.storage,
          SetupStep.passphrase,
          SetupStep.recoveryKey,
          SetupStep.you,
          SetupStep.device,
          SetupStep.emulators,
          SetupStep.games,
          SetupStep.sync,
        ];

  int get stepNumber => _steps.indexOf(step) + 1;
  int get stepCount => _steps.length;

  void beginCreate() {
    _joining = false;
    next();
  }

  void beginJoin() {
    _joining = true;
    next();
  }

  // Non-secret form values: Back keeps them.
  StorageKind kind = StorageKind.s3;
  String endpoint = '';
  String bucket = '';
  String region = 'auto';
  String accessKeyId = '';
  String? localPath;
  String playerName = '';

  String? _device;
  String? get device => _device;

  String? _recoveryKey;

  /// The recovery key, from `init` until the user confirms they saved it.
  String? get recoveryKey => _recoveryKey;

  bool _busy = false;
  bool get busy => _busy;

  /// What the last call failed with; cleared by the next call.
  dto.ConnectionState? _error;
  dto.ConnectionState? get error => _error;

  List<InstallDto> _installs = const [];
  List<InstallDto> get installs => _installs;

  bool _scanned = false;

  /// A scan finished at least once.
  bool get scanned => _scanned;

  bool _syncStarted = false;
  bool get syncStarted => _syncStarted;

  String? _addedPlayer;

  bool get supportsLocalFolder => _picker.supportsLocalFolder;
  bool get needsApply => _picker.needsApply;

  /// Where an interrupted setup resumes, from what the daemon reports
  /// (V-FLOW-2): `status` tells "no repo" from "repo". It cannot tell grants
  /// or a confirmed first sync apart, so a repo is resumed at You.
  static SetupStep resumeStep(AppState s) =>
      s.notSetUp ? SetupStep.welcome : SetupStep.you;

  static const _createBack = {
    SetupStep.storage: SetupStep.welcome,
    SetupStep.passphrase: SetupStep.storage,
    SetupStep.device: SetupStep.you,
    SetupStep.emulators: SetupStep.device,
    SetupStep.games: SetupStep.emulators,
    SetupStep.sync: SetupStep.games,
  };

  static const _joinBack = {
    SetupStep.storage: SetupStep.welcome,
    SetupStep.passphrase: SetupStep.storage,
    SetupStep.emulators: SetupStep.device,
    SetupStep.mapAccounts: SetupStep.emulators,
    SetupStep.sync: SetupStep.mapAccounts,
  };

  Map<SetupStep, SetupStep> get _back => joining ? _joinBack : _createBack;

  /// Back is absent where the repo or the recovery key already exist.
  bool get canLeaveAtStart =>
      joining && start == SetupStep.emulators && step == start && !busy;

  bool get canGoBack =>
      !canLeaveAtStart && _back.containsKey(_step) && !_busy && !_syncStarted;

  void goBack() {
    final to = _back[_step];
    if (to == null || !canGoBack) return;
    _error = null;
    _go(to);
  }

  void _go(SetupStep to) {
    _step = to;
    notifyListeners();
  }

  /// Moves on from a step that has no call of its own (Welcome, This device,
  /// Games found).
  void next() {
    if (_busy || _step == SetupStep.sync || _step == SetupStep.recoveryKey) {
      return;
    }
    _error = null;
    _go(_steps[stepNumber]);
  }

  void setKind(StorageKind k) {
    if (kind == k) return;
    kind = k;
    _error = null;
    notifyListeners();
  }

  void edit({
    String? endpoint,
    String? bucket,
    String? region,
    String? accessKeyId,
    String? playerName,
  }) {
    this.endpoint = endpoint ?? this.endpoint;
    this.bucket = bucket ?? this.bucket;
    this.region = region ?? this.region;
    this.accessKeyId = accessKeyId ?? this.accessKeyId;
    this.playerName = playerName ?? this.playerName;
  }

  /// Runs one call. Returns its value, or null when it failed ([error] is set)
  /// or another call is running.
  Future<T?> _run<T>(Future<CallResult<T>> Function() call) async {
    if (_busy) return null;
    _busy = true;
    _error = null;
    notifyListeners();
    try {
      return switch (await call()) {
        CallOk(:final value) => value,
        CallFailed(:final state) => () {
          _error = state;
          return null;
        }(),
      };
    } finally {
      _busy = false;
      notifyListeners();
    }
  }

  bool get s3Complete =>
      endpoint.trim().isNotEmpty &&
      bucket.trim().isNotEmpty &&
      accessKeyId.trim().isNotEmpty;

  /// Adds the S3 storage; the daemon probes it. On failure the flow stays on
  /// Storage with [error]. [secretAccessKey] is not kept.
  Future<void> addS3(String secretAccessKey) async {
    if (_busy) return;
    await _run<void>(
      () => _link.backendAddS3(
        endpoint: endpoint.trim(),
        bucket: bucket.trim(),
        region: region.trim().isEmpty ? 'auto' : region.trim(),
        accessKeyId: accessKeyId.trim(),
        secretAccessKey: secretAccessKey,
      ),
    );
    if (_error == null) _go(SetupStep.passphrase);
  }

  Future<void> chooseLocalFolder() async {
    final dir = await _picker.pickDirectory();
    if (dir == null) return;
    localPath = dir;
    _error = null;
    notifyListeners();
  }

  Future<void> addLocal() async {
    if (_busy) return;
    final path = localPath;
    if (path == null) return;
    await _run<void>(() => _link.backendAddFs(path));
    if (_error == null) _go(SetupStep.passphrase);
  }

  /// Creates the repo. [passphrase] is not kept; the recovery key from the
  /// daemon is, until [acknowledgeRecoveryKey].
  Future<void> createRepo(String passphrase) async {
    final made = await _run<InitDto>(() => _link.init(passphrase));
    if (made == null) return;
    _device = made.device;
    _recoveryKey = made.recoveryKey;
    _go(SetupStep.recoveryKey);
  }

  /// The user confirmed they saved the key: it is dropped here.
  void acknowledgeRecoveryKey() {
    if (_step != SetupStep.recoveryKey) return;
    _recoveryKey = null;
    _go(SetupStep.you);
  }

  Future<void> joinRepo(String secret, {required bool recovery}) async {
    final name = await _run<String>(
      () =>
          recovery ? _link.joinRecovery(secret) : _link.joinPassphrase(secret),
    );
    if (name == null) return;
    _device = name;
    _go(SetupStep.device);
  }

  List<String>? players;

  Future<void> loadPlayers() async {
    final loaded = await _run<List<String>>(() async {
      try {
        final snap = await _link.snapshot();
        return snap.connection is dto.ConnectionState_Online
            ? CallOk(snap.players)
            : CallFailed(snap.connection);
      } on Object {
        return const CallFailed(dto.ConnectionState.notRunning());
      }
    });
    if (loaded == null) return;
    players = loaded;
    notifyListeners();
  }

  String? proposedPlayer(
    String emulator,
    AccountDto account,
    List<String> available,
  ) {
    final name = account.name?.trim().toLowerCase();
    for (final player in available) {
      if (player.toLowerCase() == name) return player;
    }
    if (emulator.toLowerCase() == 'dolphin' && available.length == 1) {
      return available.single;
    }
    return null;
  }

  final _mappings = <(String, String), String>{};

  String? mappedPlayer(String emulator, AccountDto account) =>
      _mappings[(emulator, account.id)] ?? account.player;

  List<String> availablePlayers(String emulator) {
    final used = {
      for (final install in installs)
        if (install.emulator == emulator)
          for (final account in install.accounts)
            mappedPlayer(emulator, account),
    };
    return [
      for (final player in players ?? const <String>[])
        if (!used.contains(player)) player,
    ];
  }

  Future<MapOutcomeDto?> mapAccount(
    String emulator,
    AccountDto account,
    String player,
    MapChoiceDto choice,
  ) async {
    final result = await _run(
      () => _link.accountsMap(
        player: player,
        emulator: emulator,
        account: account.id,
        choice: choice,
      ),
    );
    if (result is MapOutcomeDto_Mapped) {
      _mappings[(emulator, account.id)] = player;
      notifyListeners();
    }
    return result;
  }

  Future<void> addPlayer() async {
    if (_busy) return;
    final name = playerName.trim();
    if (name.isEmpty) return;
    if (name != _addedPlayer) {
      await _run<void>(() => _link.playersAdd(name));
      if (_error != null) return;
      _addedPlayer = name;
    }
    _go(SetupStep.device);
  }

  /// Takes the device name when resuming (the daemon knows it).
  void useDevice(String? name) => _device ??= name;

  Future<void> scan() async {
    final scan = await _run<ScanDto>(_link.scan);
    if (scan != null) {
      _installs = scan.installs;
      _scanned = true;
      notifyListeners();
    }
  }

  /// One tap on a suggested folder: grants it, then scans again.
  Future<void> grant(String path) async {
    if (_busy) return;
    await _run<String>(() => _link.grantAdd(path));
    if (_error == null) await scan();
  }

  /// The picker (the emulator's folder on Android, any folder on desktop),
  /// then a new scan.
  Future<void> chooseFolder(String emulator) async {
    if (_busy) return;
    final ok = await _picker.pickEmulatorFolder(emulator);
    if (ok) await scan();
  }

  /// The saves the scan found, for the read-only list.
  List<({String emulator, SaveDto save})> get found => [
    for (final i in _installs)
      for (final s in i.saves) (emulator: i.emulator, save: s),
  ];

  /// Confirms the first sync, then requests it explicitly for both hosts.
  Future<void> startFirstSync() async {
    final completed = await _run<bool>(() async {
      final confirm = await _link.confirmFirstSync();
      if (confirm case CallFailed(:final state)) return CallFailed(state);
      final result = await _link.syncNow();
      return switch (result) {
        SyncNow_Done() => const CallOk(true),
        SyncNow_Failed(:final code) => CallFailed(
          dto.ConnectionState.failed(code: code, message: ''),
        ),
        SyncNow_TimedOut() => const CallFailed(
          dto.ConnectionState.failed(code: 'sync_timeout', message: ''),
        ),
        SyncNow_NotRunning() => const CallFailed(
          dto.ConnectionState.notRunning(),
        ),
      };
    });
    if (completed == true) {
      _syncStarted = true;
      notifyListeners();
    }
  }
}
