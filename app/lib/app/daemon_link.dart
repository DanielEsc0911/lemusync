import 'dart:async';

import '../bridge/api/daemon.dart' as frb;
import '../bridge/link/activity_model.dart';
import '../bridge/link/art_model.dart';
import '../bridge/link/calls.dart';
import '../bridge/link/config_model.dart';
import '../bridge/link/devices_model.dart';
import '../bridge/link/doctor_model.dart';
import '../bridge/link/flow_model.dart';
import '../bridge/link/model.dart';
import '../bridge/link/play.dart';
import '../bridge/link/setup_model.dart';
import 'call_result.dart';

/// The app's one door to the daemon (app-shell spec, Data flow). The screens and
/// the controller depend on this interface; tests use a fake of it.
abstract interface class DaemonLink {
  /// Live events. Listening starts the watch; cancelling the subscription
  /// stops the Rust task.
  Stream<LinkEvent> events();

  /// The daemon's state right now. Never throws: "not running" is a value.
  Future<Snapshot> snapshot();

  /// The game library, or null when it could not be read.
  Future<GamesDto?> games();

  /// Asks the daemon to sync now.
  Future<SyncNow> syncNow();

  /// The versions of one player's stream of a game, newest first.
  Future<CallResult<HistoryDto>> history({
    required String player,
    required String emulator,
    required String game,
  });

  /// Every conflicted stream.
  Future<CallResult<List<ConflictDto>>> conflicts();

  /// Every lease in the repo, this device's included.
  Future<CallResult<List<LeaseDto>>> leases();

  /// Restores a version (or a local backup by name); the daemon backs up the
  /// current save first.
  Future<CallResult<MovedDto>> restore({
    required String player,
    required String emulator,
    required String game,
    required String what,
  });

  /// Resolves a conflict by keeping one head; the others stay in history.
  Future<CallResult<MovedDto>> resolve({
    required String player,
    required String emulator,
    required String game,
    required String keep,
  });

  /// Releases this device's leases on a game; how many it released.
  Future<CallResult<int>> leaseRelease(String game);

  /// Creates the repo with a new passphrase. The recovery key in the result
  /// is shown once and never stored.
  Future<CallResult<InitDto>> init(String passphrase);

  /// Unlocks an existing repo with its passphrase; the device name.
  Future<CallResult<String>> joinPassphrase(String passphrase);

  /// Unlocks an existing repo with its recovery key; the device name.
  Future<CallResult<String>> joinRecovery(String recoveryKey);

  /// Uses a local folder as the storage.
  Future<CallResult<void>> backendAddFs(String path);

  /// Uses an S3-compatible bucket as the storage; the daemon probes it.
  Future<CallResult<void>> backendAddS3({
    required String endpoint,
    required String bucket,
    required String region,
    required String accessKeyId,
    required String secretAccessKey,
  });

  /// Grants a folder the user picked; the path the daemon stored.
  Future<CallResult<String>> grantAdd(String path);

  /// Emulator installs, accounts and saves found on this device.
  Future<CallResult<ScanDto>> scan();

  /// Adds a player.
  Future<CallResult<void>> playersAdd(String name);

  /// Maps an emulator account to a player.
  Future<CallResult<MapOutcomeDto>> accountsMap({
    required String player,
    required String emulator,
    required String account,
    required MapChoiceDto choice,
  });

  /// Tells the daemon the user confirmed the first sync on this device.
  Future<CallResult<void>> confirmFirstSync();

  /// Every device of the repo, this device first.
  Future<CallResult<List<DeviceDto>>> devices();

  /// The storage health checks (keystore, backend, repo) of the daemon's
  /// doctor: name, verdict and a stable code, never detail text.
  Future<CallResult<List<HealthCheckDto>>> doctor();

  /// The activity log, newest first. [limit] defaults to 100 (the CLI uses 50)
  /// and is clamped to 1..1000 by the bridge; [sinceMs] and [kind] narrow it.
  Future<CallResult<List<ActivityEntryDto>>> activity({
    int limit = 100,
    int? sinceMs,
    ActivityKindDto? kind,
  });

  /// One config value as JSON text ([ConfigValueDto.json]).
  Future<CallResult<ConfigValueDto>> configGet(String key);

  /// Every config value.
  Future<CallResult<List<ConfigEntryDto>>> configList();

  /// Sets a config key; the daemon validates it and a refusal is a coded
  /// failure.
  Future<CallResult<void>> configSet(String key, List<String> values);

  /// Removes a config key (back to its default).
  Future<CallResult<void>> configUnset(String key);

  /// Downloads game art on this device: each game's automatic image, or every
  /// candidate when [all]. [emulator] and [key] together limit it to one game.
  /// Failures carry the `art_*` codes (`art_download_off` while the setting is
  /// not true).
  Future<CallResult<ArtFetchDto>> artFetch({
    String? emulator,
    String? key,
    bool all = false,
  });

  /// The images on disk for one game and the selected one. No network.
  /// With [banner], the page banner's listing and choice.
  Future<CallResult<ArtListingDto>> artListing(
    String emulator,
    String key, {
    bool banner = false,
  });

  /// Imports the user's own image file for a game and picks it ([banner]: for
  /// the page banner, not the card).
  Future<CallResult<void>> artImport(
    String emulator,
    String key,
    String path, {
    bool banner = false,
  });

  /// Picks an image of a game ([id]: a candidate id or `custom`); null goes
  /// back to automatic. `none` is only valid with [banner].
  Future<CallResult<void>> artChoose(
    String emulator,
    String key,
    String? id, {
    bool banner = false,
  });

  /// A play session. It starts when [PlaySession.updates] is listened to.
  PlaySession play({
    required String player,
    required String emulator,
    required String game,
  });
}

/// One play session: steps and questions come in on [updates]; each question
/// is answered with [answer]. Cancelling [updates] ends the app's link to the
/// session (the daemon keeps a running game's session, uploads and releases
/// the lease).
abstract interface class PlaySession {
  Stream<PlayUpdate> get updates;

  /// Answers the waiting question; false when no session runs.
  bool answer(PlayAnswerDto answer);
}

/// [DaemonLink] over the generated bridge. The only file outside `lib/bridge/`
/// that imports it.
final class FrbDaemonLink implements DaemonLink {
  /// [newHandle] and [newPlayHandle] replace the native handles in tests.
  FrbDaemonLink({
    frb.WatchHandle Function()? newHandle,
    frb.PlayHandle Function()? newPlayHandle,
  }) : _newHandle = newHandle ?? frb.WatchHandle.new,
       _newPlayHandle = newPlayHandle ?? frb.PlayHandle.new;

  final frb.WatchHandle Function() _newHandle;
  final frb.PlayHandle Function() _newPlayHandle;

  @override
  Stream<LinkEvent> events() {
    frb.WatchHandle? handle;
    StreamSubscription<LinkEvent>? inner;
    late final StreamController<LinkEvent> controller;
    controller = StreamController<LinkEvent>(
      onListen: () {
        handle = _newHandle();
        inner = handle!.watch().listen(
          controller.add,
          onError: controller.addError,
          onDone: controller.close,
        );
      },
      // Dart stopped listening: end the Rust task now (V-SHELL-11). The Rust
      // side only notices a closed sink on its next emit.
      onCancel: () async {
        try {
          await inner?.cancel();
        } finally {
          await handle?.stop();
        }
      },
    );
    return controller.stream;
  }

  @override
  Future<Snapshot> snapshot() => frb.snapshot();

  @override
  Future<GamesDto?> games() => frb.games();

  @override
  Future<SyncNow> syncNow() => frb.syncNow();

  @override
  Future<CallResult<HistoryDto>> history({
    required String player,
    required String emulator,
    required String game,
  }) =>
      guard(() => frb.history(player: player, emulator: emulator, game: game));

  @override
  Future<CallResult<List<ConflictDto>>> conflicts() => guard(frb.conflicts);

  @override
  Future<CallResult<List<LeaseDto>>> leases() => guard(frb.leases);

  @override
  Future<CallResult<MovedDto>> restore({
    required String player,
    required String emulator,
    required String game,
    required String what,
  }) => guard(
    () =>
        frb.restore(player: player, emulator: emulator, game: game, what: what),
  );

  @override
  Future<CallResult<MovedDto>> resolve({
    required String player,
    required String emulator,
    required String game,
    required String keep,
  }) => guard(
    () =>
        frb.resolve(player: player, emulator: emulator, game: game, keep: keep),
  );

  @override
  Future<CallResult<int>> leaseRelease(String game) =>
      guard(() => frb.leaseRelease(game: game));

  @override
  Future<CallResult<InitDto>> init(String passphrase) =>
      guard(() => frb.init(passphrase: passphrase));

  @override
  Future<CallResult<String>> joinPassphrase(String passphrase) =>
      guard(() => frb.joinPassphrase(passphrase: passphrase));

  @override
  Future<CallResult<String>> joinRecovery(String recoveryKey) =>
      guard(() => frb.joinRecovery(recoveryKey: recoveryKey));

  @override
  Future<CallResult<void>> backendAddFs(String path) =>
      guard(() => frb.backendAddFs(path: path));

  @override
  Future<CallResult<void>> backendAddS3({
    required String endpoint,
    required String bucket,
    required String region,
    required String accessKeyId,
    required String secretAccessKey,
  }) => guard(
    () => frb.backendAddS3(
      endpoint: endpoint,
      bucket: bucket,
      region: region,
      accessKeyId: accessKeyId,
      secretAccessKey: secretAccessKey,
    ),
  );

  @override
  Future<CallResult<String>> grantAdd(String path) =>
      guard(() => frb.grantAdd(path: path));

  @override
  Future<CallResult<ScanDto>> scan() => guard(frb.scan);

  @override
  Future<CallResult<void>> playersAdd(String name) =>
      guard(() => frb.playersAdd(name: name));

  @override
  Future<CallResult<MapOutcomeDto>> accountsMap({
    required String player,
    required String emulator,
    required String account,
    required MapChoiceDto choice,
  }) => guard(
    () => frb.accountsMap(
      player: player,
      emulator: emulator,
      account: account,
      choice: choice,
    ),
  );

  @override
  Future<CallResult<void>> confirmFirstSync() => guard(frb.confirmFirstSync);

  @override
  Future<CallResult<List<DeviceDto>>> devices() => guard(frb.devices);

  @override
  Future<CallResult<List<HealthCheckDto>>> doctor() => guard(frb.doctor);

  @override
  Future<CallResult<List<ActivityEntryDto>>> activity({
    int limit = 100,
    int? sinceMs,
    ActivityKindDto? kind,
  }) => guard(
    () => frb.activity(
      limit: limit,
      sinceMs: sinceMs == null ? null : BigInt.from(sinceMs),
      kind: kind,
    ),
  );

  @override
  Future<CallResult<ConfigValueDto>> configGet(String key) =>
      guard(() => frb.configGet(key: key));

  @override
  Future<CallResult<List<ConfigEntryDto>>> configList() =>
      guard(frb.configList);

  @override
  Future<CallResult<void>> configSet(String key, List<String> values) =>
      guard(() => frb.configSet(key: key, values: values));

  @override
  Future<CallResult<void>> configUnset(String key) =>
      guard(() => frb.configUnset(key: key));

  @override
  Future<CallResult<ArtFetchDto>> artFetch({
    String? emulator,
    String? key,
    bool all = false,
  }) => guard(() => frb.artFetch(emulator: emulator, key: key, all: all));

  @override
  Future<CallResult<ArtListingDto>> artListing(
    String emulator,
    String key, {
    bool banner = false,
  }) =>
      guard(() => frb.artListing(emulator: emulator, key: key, banner: banner));

  @override
  Future<CallResult<void>> artImport(
    String emulator,
    String key,
    String path, {
    bool banner = false,
  }) => guard(
    () =>
        frb.artImport(emulator: emulator, key: key, path: path, banner: banner),
  );

  @override
  Future<CallResult<void>> artChoose(
    String emulator,
    String key,
    String? id, {
    bool banner = false,
  }) => guard(
    () => frb.artChoose(emulator: emulator, key: key, id: id, banner: banner),
  );

  @override
  PlaySession play({
    required String player,
    required String emulator,
    required String game,
  }) => _FrbPlaySession(_newPlayHandle, player, emulator, game);
}

final class _FrbPlaySession implements PlaySession {
  _FrbPlaySession(this._newHandle, this._player, this._emulator, this._game);

  final frb.PlayHandle Function() _newHandle;
  final String _player;
  final String _emulator;
  final String _game;
  frb.PlayHandle? _handle;

  @override
  late final Stream<PlayUpdate> updates = _start();

  Stream<PlayUpdate> _start() {
    StreamSubscription<PlayUpdate>? inner;
    late final StreamController<PlayUpdate> controller;
    controller = StreamController<PlayUpdate>(
      onListen: () {
        final handle = _handle = _newHandle();
        inner = handle
            .play(player: _player, emulator: _emulator, game: _game)
            .listen(
              controller.add,
              onError: controller.addError,
              onDone: controller.close,
            );
      },
      // As events(): stop the Rust side now, not on its next emit.
      onCancel: () async {
        try {
          await inner?.cancel();
        } finally {
          await _handle?.stop();
        }
      },
    );
    return controller.stream;
  }

  @override
  bool answer(PlayAnswerDto answer) => _handle?.answer(answer: answer) ?? false;
}
