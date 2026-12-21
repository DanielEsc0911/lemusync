import 'dart:async';
import 'dart:convert';

import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/daemon_link.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/art_model.dart';
import 'package:lemusync/bridge/link/calls.dart';
import 'package:lemusync/bridge/link/config_model.dart';
import 'package:lemusync/bridge/link/devices_model.dart';
import 'package:lemusync/bridge/link/doctor_model.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/play.dart';
import 'package:lemusync/bridge/link/setup_model.dart';

const _notRunning = CallFailed<Never>(dto.ConnectionState.notRunning());

/// A [DaemonLink] for tests: never loads the native library.
class FakeDaemonLink implements DaemonLink {
  final StreamController<dto.LinkEvent> _events =
      StreamController<dto.LinkEvent>.broadcast();

  dto.Snapshot next = const dto.Snapshot(
    connection: dto.ConnectionState.notRunning(),
    players: [],
  );
  dto.GamesDto? nextGames;
  Future<SyncNow>? pendingSyncNow;
  SyncNow nextSyncNow = const SyncNow.done();

  int snapshotCalls = 0;
  int gamesCalls = 0;
  int syncNowCalls = 0;

  /// When set, `snapshot`, `games` and `syncNow` throw it (a broken bridge).
  Object? throwOnCall;

  bool get hasListener => _events.hasListener;

  void emit(dto.LinkEvent event) => _events.add(event);
  void emitError(Object error) => _events.addError(error);

  @override
  Stream<dto.LinkEvent> events() => _events.stream;

  @override
  Future<dto.Snapshot> snapshot() async {
    snapshotCalls++;
    if (throwOnCall case final e?) throw e;
    return next;
  }

  @override
  Future<dto.GamesDto?> games() async {
    gamesCalls++;
    if (throwOnCall case final e?) throw e;
    return nextGames;
  }

  @override
  Future<SyncNow> syncNow() async {
    syncNowCalls++;
    if (throwOnCall case final e?) throw e;
    return pendingSyncNow ?? nextSyncNow;
  }

  // Game flows (3c): each call is logged in [calls] and answers the matching
  // `next…` value (not running by default). They never throw: the real link
  // turns every failure into a CallFailed.

  /// One line per flow call, e.g. `restore Ana cemu aa v1`.
  final List<String> calls = [];

  CallResult<HistoryDto> nextHistory = _notRunning;
  CallResult<List<ConflictDto>> nextConflicts = _notRunning;
  CallResult<List<LeaseDto>> nextLeases = _notRunning;
  CallResult<MovedDto> nextRestore = _notRunning;
  CallResult<MovedDto> nextResolve = _notRunning;

  /// Each queued gate answers one `conflicts()` call, in call order.
  final List<Completer<CallResult<List<ConflictDto>>>> conflictGates = [];

  /// When set, `resolve` waits for it.
  Completer<CallResult<MovedDto>>? resolveGate;
  CallResult<int> nextLeaseRelease = _notRunning;

  // Setup calls (3c Task 9). Secrets are never written to [calls]: the line
  // says only that one was sent.
  CallResult<InitDto> nextInit = _notRunning;
  CallResult<String> nextJoin = _notRunning;
  CallResult<void> nextBackendAdd = _notRunning;
  CallResult<String> nextGrantAdd = _notRunning;
  CallResult<ScanDto> nextScan = _notRunning;
  CallResult<void> nextPlayersAdd = _notRunning;

  /// When set, `playersAdd` waits for it.
  Completer<CallResult<void>>? playersAddGate;

  /// When set, `configGet` waits for it.
  Completer<CallResult<ConfigValueDto>>? configGetGate;
  CallResult<MapOutcomeDto> nextAccountsMap = _notRunning;
  CallResult<void> nextConfirmFirstSync = _notRunning;

  // Devices, activity and config (3d Task 7), scripted like the flows.
  CallResult<List<DeviceDto>> nextDevices = _notRunning;
  CallResult<List<HealthCheckDto>> nextDoctor = _notRunning;
  CallResult<List<ActivityEntryDto>> nextActivity = _notRunning;
  CallResult<List<ConfigEntryDto>> nextConfigList = _notRunning;
  CallResult<void> nextConfigSet = _notRunning;
  CallResult<void> nextConfigUnset = _notRunning;

  /// Config values by key (JSON text); `configGet` of a key not in it is
  /// [nextConfigGetMissing], and a `configSet` that succeeds stores `values`
  /// typed the way the daemon does (config_keys.rs `typed_value`): the
  /// `notifications.*` keys are JSON bools, `leases.ttl_secs` is a JSON
  /// number, a list key (several values) is a JSON array, anything else is a
  /// JSON string (enums, paths, aliases).
  final Map<String, String> configValues = {};
  CallResult<ConfigValueDto> nextConfigGetMissing = _notRunning;

  // Game art (library-art Task 6), scripted like the flows and logged in
  // [calls]: `art_fetch <emulator|-> <key|-> all|auto`, `art_listing e k`,
  // `art_import e k path`, `art_choose e k <id|->`.
  CallResult<ArtFetchDto> nextArtFetch = _notRunning;
  CallResult<ArtListingDto> nextArtListing = _notRunning;
  CallResult<void> nextArtImport = _notRunning;
  CallResult<void> nextArtChoose = _notRunning;

  /// The play sessions started, newest last.
  final List<FakePlaySession> plays = [];

  @override
  Future<CallResult<HistoryDto>> history({
    required String player,
    required String emulator,
    required String game,
  }) async {
    calls.add('history $player $emulator $game');
    return nextHistory;
  }

  @override
  Future<CallResult<List<ConflictDto>>> conflicts() async {
    calls.add('conflicts');
    if (conflictGates.isNotEmpty) return conflictGates.removeAt(0).future;
    return nextConflicts;
  }

  @override
  Future<CallResult<List<LeaseDto>>> leases() async {
    calls.add('leases');
    return nextLeases;
  }

  @override
  Future<CallResult<MovedDto>> restore({
    required String player,
    required String emulator,
    required String game,
    required String what,
  }) async {
    calls.add('restore $player $emulator $game $what');
    return nextRestore;
  }

  @override
  Future<CallResult<MovedDto>> resolve({
    required String player,
    required String emulator,
    required String game,
    required String keep,
  }) async {
    calls.add('resolve $player $emulator $game $keep');
    if (resolveGate case final g?) return g.future;
    return nextResolve;
  }

  @override
  Future<CallResult<int>> leaseRelease(String game) async {
    calls.add('lease_release $game');
    return nextLeaseRelease;
  }

  @override
  Future<CallResult<InitDto>> init(String passphrase) async {
    calls.add('init');
    return nextInit;
  }

  @override
  Future<CallResult<String>> joinPassphrase(String passphrase) async {
    calls.add('join_passphrase');
    return nextJoin;
  }

  @override
  Future<CallResult<String>> joinRecovery(String recoveryKey) async {
    calls.add('join_recovery');
    return nextJoin;
  }

  @override
  Future<CallResult<void>> backendAddFs(String path) async {
    calls.add('backend_add_fs $path');
    return nextBackendAdd;
  }

  @override
  Future<CallResult<void>> backendAddS3({
    required String endpoint,
    required String bucket,
    required String region,
    required String accessKeyId,
    required String secretAccessKey,
  }) async {
    calls.add('backend_add_s3 $endpoint $bucket $region $accessKeyId');
    return nextBackendAdd;
  }

  @override
  Future<CallResult<String>> grantAdd(String path) async {
    calls.add('grant_add $path');
    return nextGrantAdd;
  }

  @override
  Future<CallResult<ScanDto>> scan() async {
    calls.add('scan');
    return nextScan;
  }

  @override
  Future<CallResult<void>> playersAdd(String name) async {
    calls.add('players_add $name');
    final gate = playersAddGate;
    if (gate != null) return gate.future;
    return nextPlayersAdd;
  }

  @override
  Future<CallResult<MapOutcomeDto>> accountsMap({
    required String player,
    required String emulator,
    required String account,
    required MapChoiceDto choice,
  }) async {
    calls.add('accounts_map $player $emulator $account ${choice.name}');
    return nextAccountsMap;
  }

  @override
  Future<CallResult<void>> confirmFirstSync() async {
    calls.add('confirm_first_sync');
    return nextConfirmFirstSync;
  }

  @override
  Future<CallResult<List<DeviceDto>>> devices() async {
    calls.add('devices');
    return nextDevices;
  }

  @override
  Future<CallResult<List<HealthCheckDto>>> doctor() async {
    calls.add('doctor');
    return nextDoctor;
  }

  @override
  Future<CallResult<List<ActivityEntryDto>>> activity({
    int limit = 100,
    int? sinceMs,
    ActivityKindDto? kind,
  }) async {
    calls.add('activity $limit ${sinceMs ?? '-'} ${kind?.name ?? '-'}');
    return nextActivity;
  }

  static String _typed(String key, List<String> values) {
    if (values.length != 1) return jsonEncode(values);
    final v = values.single;
    if (key.startsWith('notifications.') && (v == 'true' || v == 'false')) {
      return v;
    }
    if (key == 'art.download' && (v == 'true' || v == 'false')) return v;
    if (key == 'leases.ttl_secs' && int.tryParse(v) != null) return v;
    return jsonEncode(v);
  }

  @override
  Future<CallResult<ConfigValueDto>> configGet(String key) async {
    calls.add('config_get $key');
    final gate = configGetGate;
    if (gate != null) return gate.future;
    final json = configValues[key];
    return json == null
        ? nextConfigGetMissing
        : CallOk(ConfigValueDto(json: json));
  }

  @override
  Future<CallResult<List<ConfigEntryDto>>> configList() async {
    calls.add('config_list');
    return nextConfigList;
  }

  @override
  Future<CallResult<void>> configSet(String key, List<String> values) async {
    calls.add('config_set $key ${values.join(',')}');
    final result = nextConfigSet;
    if (result is CallOk<void>) {
      configValues[key] = _typed(key, values);
    }
    return result;
  }

  @override
  Future<CallResult<void>> configUnset(String key) async {
    calls.add('config_unset $key');
    final result = nextConfigUnset;
    if (result is CallOk<void>) configValues.remove(key);
    return result;
  }

  @override
  Future<CallResult<ArtFetchDto>> artFetch({
    String? emulator,
    String? key,
    bool all = false,
  }) async {
    calls.add(
      'art_fetch ${emulator ?? '-'} ${key ?? '-'} ${all ? 'all' : 'auto'}',
    );
    return nextArtFetch;
  }

  @override
  Future<CallResult<ArtListingDto>> artListing(
    String emulator,
    String key, {
    bool banner = false,
  }) async {
    calls.add('art_listing $emulator $key${banner ? ' banner' : ''}');
    return nextArtListing;
  }

  @override
  Future<CallResult<void>> artImport(
    String emulator,
    String key,
    String path, {
    bool banner = false,
  }) async {
    calls.add('art_import $emulator $key $path${banner ? ' banner' : ''}');
    return nextArtImport;
  }

  @override
  Future<CallResult<void>> artChoose(
    String emulator,
    String key,
    String? id, {
    bool banner = false,
  }) async {
    calls.add(
      'art_choose $emulator $key ${id ?? '-'}${banner ? ' banner' : ''}',
    );
    return nextArtChoose;
  }

  @override
  PlaySession play({
    required String player,
    required String emulator,
    required String game,
  }) {
    calls.add('play $player $emulator $game');
    final s = FakePlaySession();
    plays.add(s);
    return s;
  }
}

/// A scripted play session: the test pushes updates with [push] and reads the
/// answers the app gave in [answers].
class FakePlaySession implements PlaySession {
  final StreamController<PlayUpdate> _updates = StreamController<PlayUpdate>(
    sync: true,
  );
  final List<PlayAnswerDto> answers = [];
  bool get listening => _updates.hasListener;
  bool cancelled = false;

  FakePlaySession() {
    _updates.onCancel = () => cancelled = true;
  }

  void push(PlayUpdate u) => _updates.add(u);
  Future<void> end() => _updates.close();

  @override
  Stream<PlayUpdate> get updates => _updates.stream;

  @override
  bool answer(PlayAnswerDto answer) {
    if (cancelled) return false;
    answers.add(answer);
    return true;
  }
}
