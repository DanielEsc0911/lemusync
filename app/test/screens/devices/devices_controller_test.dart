import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/devices_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/devices/devices_controller.dart';

import '../../support/fake_link.dart';
import '../games/games_screen_test.dart' show entry;

DeviceDto device(
  String id, {
  String? name,
  int? lastSeenMs,
  bool thisDevice = false,
  List<DeviceSessionDto> sessions = const [],
}) => DeviceDto(
  id: id,
  name: name ?? id,
  lastSeenMs: lastSeenMs == null ? null : BigInt.from(lastSeenMs),
  thisDevice: thisDevice,
  sessions: sessions,
);

DeviceSessionDto sess(String stream, {String player = 'Ana'}) =>
    DeviceSessionDto(
      stream: stream,
      player: player,
      game: stream.split('/').last,
      sinceMs: BigInt.from(1000),
    );

void main() {
  late FakeDaemonLink link;
  late DevicesController c;

  setUp(() {
    link = FakeDaemonLink();
    c = DevicesController(link);
    addTearDown(c.dispose);
  });

  test('starts with nothing loaded', () {
    expect(c.result, isNull);
    expect(link.calls, isNot(contains('devices')));
  });

  test('load stores the devices, this device first', () async {
    link.nextDevices = CallOk([
      device('a', name: 'Deck'),
      device('b', name: 'Desktop', thisDevice: true),
    ]);
    await c.load();
    final list = c.devices!;
    expect(list.map((d) => d.name), ['Desktop', 'Deck']);
    expect(list.first.thisDevice, isTrue);
  });

  test('an unknown last seen stays null, not an error', () async {
    link.nextDevices = CallOk([device('a')]);
    await c.load();
    expect(c.devices!.single.lastSeenMs, isNull);
    expect(c.error, isNull);
  });

  test('a failed call keeps its code', () async {
    link.nextDevices = const CallFailed(
      dto.ConnectionState.failed(code: 'engine_locked', message: 'm'),
    );
    await c.load();
    expect(c.devices, isNull);
    expect(c.error, 'engine_locked');
  });

  test('a failure that is not a coded one has the connection code', () async {
    link.nextDevices = const CallFailed(dto.ConnectionState.notRunning());
    await c.load();
    expect(c.error, 'not_running');
  });

  test('an empty list is a result, not an error', () async {
    link.nextDevices = const CallOk([]);
    await c.load();
    expect(c.devices, isEmpty);
    expect(c.error, isNull);
  });

  test('a late answer from an older load is dropped', () async {
    link.nextDevices = CallOk([device('old')]);
    final first = c.load();
    link.nextDevices = CallOk([device('new')]);
    await c.load();
    await first;
    expect(c.devices!.single.id, 'new');
  });

  group('gameName', () {
    final games = [entry('botw', name: 'Zelda'), entry('nameless')];
    test('resolves the name from the games the app has', () {
      expect(gameName(games, sess('ryujinx/botw')), 'Zelda');
    });
    test('matches the key ignoring ASCII case', () {
      expect(gameName(games, sess('RYUJINX/BotW')), 'Zelda');
    });
    test('falls back to the key without a name or a match', () {
      expect(gameName(games, sess('ryujinx/nameless')), 'nameless');
      expect(gameName(games, sess('yuzu/other')), 'other');
    });
  });
}
