import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/config_model.dart';
import 'package:lemusync/bridge/link/devices_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;

import '../support/fake_link.dart';

void main() {
  configFakeTests();
  final entry = ActivityEntryDto(
    tsMs: BigInt.from(5),
    kind: ActivityKindDto.conflict,
    game: 'aa',
  );

  test('devices and activity answer what the test scripted', () async {
    final link = FakeDaemonLink();
    expect(await link.devices(), isA<CallFailed<List<DeviceDto>>>());
    link.nextDevices = CallOk([
      DeviceDto(
        id: 'd1',
        name: 'deck',
        lastSeenMs: BigInt.from(9),
        thisDevice: true,
        sessions: const [],
      ),
    ]);
    link.nextActivity = CallOk([entry]);
    final devices = await link.devices() as CallOk<List<DeviceDto>>;
    expect(devices.value.single.name, 'deck');
    final got = await link.activity(
      limit: 20,
      sinceMs: 7,
      kind: ActivityKindDto.conflict,
    );
    expect((got as CallOk<List<ActivityEntryDto>>).value, [entry]);
    expect(link.calls, ['devices', 'devices', 'activity 20 7 conflict']);
  });

  test('config set, get, list and unset round-trip', () async {
    final link = FakeDaemonLink();
    link.nextConfigSet = const CallOk(null);
    link.nextConfigUnset = const CallOk(null);
    expect(await link.configSet('ui.theme', ['dark']), isA<CallOk<void>>());
    final got = await link.configGet('ui.theme') as CallOk<ConfigValueDto>;
    expect(got.value.json, '"dark"');
    await link.configUnset('ui.theme');
    expect(await link.configGet('ui.theme'), isA<CallFailed<ConfigValueDto>>());
  });

  test('a refused config set is a coded value, not a throw', () async {
    final link = FakeDaemonLink();
    const refused = CallFailed<void>(
      dto.ConnectionState.failed(code: 'config_invalid', message: 'no'),
    );
    link.nextConfigSet = refused;
    final r = await link.configSet('ui.theme', ['neon']);
    expect(r, refused);
    expect(link.configValues, isEmpty);
  });

  test('guard maps a bridge ConnectionState error to its code', () async {
    final r = await guard<List<DeviceDto>>(
      () async =>
          throw const dto.ConnectionState.failed(code: 'no_repo', message: 'x'),
    );
    expect(
      r,
      const CallFailed<List<DeviceDto>>(
        dto.ConnectionState.failed(code: 'no_repo', message: 'x'),
      ),
    );
  });
}

void configFakeTests() {
  test('the fake types values like the daemon', () async {
    final link = FakeDaemonLink();
    link.nextConfigSet = const CallOk(null);
    await link.configSet('notifications.enabled', ['true']);
    await link.configSet('leases.ttl_secs', ['300']);
    await link.configSet('ui.theme', ['dark']);
    expect(link.configValues['notifications.enabled'], 'true');
    expect(link.configValues['leases.ttl_secs'], '300');
    expect(link.configValues['ui.theme'], '"dark"');
  });

  test('configList answers what the test scripted', () async {
    final link = FakeDaemonLink();
    final rows = [
      const ConfigEntryDto(
        key: 'ui.theme',
        value: ConfigValueDto(json: '"dark"'),
      ),
    ];
    link.nextConfigList = CallOk(rows);
    final got = await link.configList() as CallOk<List<ConfigEntryDto>>;
    expect(got.value, rows);
    expect(link.calls, ['config_list']);
  });

  test('activity() default limit is 100', () async {
    final link = FakeDaemonLink();
    await link.activity();
    expect(link.calls, ['activity 100 - -']);
  });
}
