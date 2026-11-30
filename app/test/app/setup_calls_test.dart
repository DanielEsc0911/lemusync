import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/setup_model.dart';

import '../support/fake_link.dart';

void main() {
  test('setup calls answer what the test scripts and log no secrets', () async {
    final link = FakeDaemonLink();
    expect(await link.init('pw-one'), isA<CallFailed<InitDto>>());

    link.nextInit = const CallOk(InitDto(device: 'deck', recoveryKey: 'RK-1'));
    link.nextAccountsMap = const CallOk(
      MapOutcomeDto.needsChoice(games: ['aa']),
    );
    link.nextBackendAdd = const CallFailed(
      dto.ConnectionState.failed(code: 'probe', message: 'no'),
    );

    final init = await link.init('pw-one') as CallOk<InitDto>;
    expect(init.value.recoveryKey, 'RK-1');
    expect(await link.joinPassphrase('pw-two'), isA<CallFailed<String>>());
    await link.joinRecovery('RK-1');
    final s3 = await link.backendAddS3(
      endpoint: 'https://e',
      bucket: 'b',
      region: 'auto',
      accessKeyId: 'AKID',
      secretAccessKey: 'sk-secret',
    );
    expect(s3, isA<CallFailed<void>>());
    final map = await link.accountsMap(
      player: 'Ana',
      emulator: 'cemu',
      account: '8001',
      choice: MapChoiceDto.replace,
    );
    expect(map, isA<CallOk<MapOutcomeDto>>());

    expect(link.calls, [
      'init',
      'init',
      'join_passphrase',
      'join_recovery',
      'backend_add_s3 https://e b auto AKID',
      'accounts_map Ana cemu 8001 replace',
    ]);
    expect(link.calls.join(), isNot(contains('pw-')));
    expect(link.calls.join(), isNot(contains('sk-secret')));
  });
}
