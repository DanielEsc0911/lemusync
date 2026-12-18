import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_state.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/setup_model.dart';
import 'package:lemusync/screens/setup/setup_controller.dart';

import '../../support/fake_link.dart';
import '../harness.dart';

const _ok = CallOk<void>(null);

InstallDto install({
  String emulator = 'Dolphin',
  bool granted = true,
  List<String> needsGrant = const [],
  List<SaveDto> saves = const [],
}) => InstallDto(
  emulator: emulator,
  base: '/b',
  granted: granted,
  needsGrant: needsGrant,
  accounts: const [],
  saves: saves,
);

void main() {
  late FakeDaemonLink link;
  late FakeFolderPicker picker;
  late SetupController c;

  setUp(() {
    link = FakeDaemonLink();
    picker = FakeFolderPicker();
    c = SetupController(link, picker);
  });

  Future<void> toPassphrase() async {
    c.next();
    c.edit(endpoint: 'https://e', bucket: 'b', accessKeyId: 'AK');
    link.nextBackendAdd = _ok;
    await c.addS3('sekret');
  }

  test('storage probe passes to the passphrase and keeps no secret', () async {
    await toPassphrase();
    expect(c.step, SetupStep.passphrase);
    expect(link.calls.last, 'backend_add_s3 https://e b auto AK');
    expect(link.calls.join(), isNot(contains('sekret')));
  });

  test('a failed probe stays on Storage with the error', () async {
    c.next();
    c.edit(endpoint: 'https://e', bucket: 'b', accessKeyId: 'AK');
    link.nextBackendAdd = const CallFailed(
      dto.ConnectionState.failed(code: 'backend_auth', message: 'no'),
    );
    await c.addS3('x');
    expect(c.step, SetupStep.storage);
    expect((c.error as dto.ConnectionState_Failed).code, 'backend_auth');
    c.next();
    expect(c.error, isNull);
  });

  test('Back keeps the typed values', () async {
    await toPassphrase();
    c.goBack();
    expect(c.step, SetupStep.storage);
    expect(c.endpoint, 'https://e');
    expect(c.accessKeyId, 'AK');
  });

  test('local folder uses the picker and backend_add_fs', () async {
    picker.directory = '/saves';
    c.next();
    c.setKind(StorageKind.local);
    await c.chooseLocalFolder();
    link.nextBackendAdd = _ok;
    await c.addLocal();
    expect(link.calls.last, 'backend_add_fs /saves');
    expect(c.step, SetupStep.passphrase);
  });

  test('the recovery key is held until acknowledged, then dropped', () async {
    await toPassphrase();
    link.nextInit = const CallOk(InitDto(device: 'deck', recoveryKey: 'RK-1'));
    await c.createRepo('pw');
    expect(c.step, SetupStep.recoveryKey);
    expect(c.recoveryKey, 'RK-1');
    expect(c.device, 'deck');
    expect(c.canGoBack, isFalse);
    c.next();
    expect(c.step, SetupStep.recoveryKey, reason: 'the key cannot be skipped');
    c.acknowledgeRecoveryKey();
    expect(c.recoveryKey, isNull);
    expect(c.step, SetupStep.you);
    expect(link.calls.join(), isNot(contains('pw')));
  });

  test('a failed init stays on the passphrase', () async {
    await toPassphrase();
    link.nextInit = const CallFailed(
      dto.ConnectionState.failed(code: 'backend', message: ''),
    );
    await c.createRepo('pw');
    expect(c.step, SetupStep.passphrase);
    expect(c.recoveryKey, isNull);
  });

  test('player is added once; Back then Next reuses it', () async {
    final started = SetupController(link, picker, start: SetupStep.you);
    started.edit(playerName: ' Ana ');
    link.nextPlayersAdd = _ok;
    await started.addPlayer();
    expect(started.step, SetupStep.device);
    started.goBack();
    await started.addPlayer();
    expect(link.calls.where((l) => l.startsWith('players_add')), [
      'players_add Ana',
    ]);
  });

  test('scan, grant with one tap, scan again', () async {
    final s = SetupController(link, picker, start: SetupStep.emulators);
    link.nextScan = CallOk(
      ScanDto(
        installs: [
          install(granted: false, needsGrant: ['/g']),
        ],
      ),
    );
    await s.scan();
    expect(s.installs.single.needsGrant, ['/g']);
    link.nextGrantAdd = const CallOk('/g');
    link.nextScan = CallOk(ScanDto(installs: [install()]));
    await s.grant('/g');
    expect(link.calls, ['scan', 'grant_add /g', 'scan']);
    expect(s.installs.single.needsGrant, isEmpty);
  });

  test('choosing an emulator folder scans again; cancel does not', () async {
    final s = SetupController(link, picker, start: SetupStep.emulators);
    link.nextScan = CallOk(ScanDto(installs: [install()]));
    picker.pick = false;
    await s.chooseFolder('Dolphin');
    expect(link.calls, isEmpty);
    picker.pick = true;
    await s.chooseFolder('Dolphin');
    expect(picker.picked, ['Dolphin', 'Dolphin']);
    expect(link.calls, ['scan']);
  });

  test('first sync confirms once the user starts it', () async {
    final s = SetupController(link, picker, start: SetupStep.sync);
    link.nextConfirmFirstSync = _ok;
    expect(s.syncStarted, isFalse);
    await s.startFirstSync();
    expect(link.calls, ['confirm_first_sync']);
    expect(link.syncNowCalls, 1);
    expect(s.syncStarted, isTrue);
  });

  for (final recovery in [false, true]) {
    test('join with ${recovery ? 'a recovery key' : 'a passphrase'}', () async {
      c.beginJoin();
      c.edit(endpoint: 'https://e', bucket: 'b', accessKeyId: 'AK');
      link.nextBackendAdd = _ok;
      await c.addS3('storage-secret');
      link.nextJoin = const CallOk('phone');
      await c.joinRepo('repo-secret', recovery: recovery);
      expect(c.device, 'phone');
      expect(c.step, SetupStep.device);
      expect(c.canGoBack, isFalse);
      c.next();
      expect(c.step, SetupStep.emulators);
      c.next();
      expect(c.step, SetupStep.mapAccounts);
      expect(link.calls, [
        'backend_add_s3 https://e b auto AK',
        recovery ? 'join_recovery' : 'join_passphrase',
      ]);
    });
  }

  test('proposes the matching player or the sole player for Dolphin', () {
    const named = AccountDto(id: 'a', name: 'Daniel');
    const implicit = AccountDto(id: 'default');
    expect(c.proposedPlayer('dolphin', named, ['Ana', 'Daniel']), 'Daniel');
    expect(c.proposedPlayer('dolphin', implicit, ['Daniel']), 'Daniel');
    expect(c.proposedPlayer('dolphin', implicit, ['Ana', 'Daniel']), isNull);
  });

  test('resume: no repo restarts, a repo resumes at You (V-FLOW-2)', () {
    AppState st(dto.ErrorKindDto? e) => AppState(
      connection: online,
      status: status(dto.StateDto.synced, error: e),
    );
    expect(
      SetupController.resumeStep(st(dto.ErrorKindDto.notSetUp)),
      SetupStep.welcome,
    );
    expect(SetupController.resumeStep(st(null)), SetupStep.you);
  });
}
