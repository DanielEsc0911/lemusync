@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/app_scope.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/devices_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/devices/devices_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../../support/golden.dart';
import '../games/games_screen_test.dart' show entry;
import '../harness.dart';
import 'devices_controller_test.dart' show device;

void main() {
  setUpAll(loadBrandFonts);

  final list = CallOk<List<DeviceDto>>([
    device(
      'b',
      name: 'Desktop',
      thisDevice: true,
      lastSeenMs: ago(const Duration(seconds: 20)),
      sessions: [
        DeviceSessionDto(
          stream: 'ryujinx/botw',
          player: 'Ana',
          game: 'botw',
          sinceMs: BigInt.from(ago(const Duration(minutes: 2))),
        ),
      ],
    ),
    device('a', name: 'Steam Deck', lastSeenMs: ago(const Duration(hours: 3))),
    device('c', name: 'Old laptop'),
  ]);

  Future<void> shoot(
    WidgetTester t,
    String name,
    CallResult<List<DeviceDto>> result, {
    List<Locale> locales = const [Locale('en')],
    List<Size> sizes = const [
      Size(390, 844),
      Size(900, 1000),
      Size(1400, 1000),
    ],
  }) async {
    final link = FakeDaemonLink()..nextDevices = result;
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [entry('botw', name: 'Zelda: Breath of the Wild')],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await goldenMatrix(
      t,
      name,
      () => Builder(
        builder: (context) => AppScope(
          controller: c,
          child: SizedBox.fromSize(
            size: MediaQuery.sizeOf(context),
            child: DevicesScreen(clock: () => now, onOpenSettings: () {}),
          ),
        ),
      ),
      sizes: sizes,
      locales: locales,
      settle: (t) async {
        await t.pump();
        await t.pump();
      },
      themes: const {'light': LsColors.light},
    );
  }

  final linux = !Platform.isLinux;

  testWidgets('devices list en', (t) async {
    await shoot(t, 'devices_list', list);
  }, skip: linux);

  testWidgets('devices list es', (t) async {
    await shoot(
      t,
      'devices_list',
      list,
      locales: const [Locale('es')],
      sizes: const [Size(390, 844)],
    );
  }, skip: linux);

  testWidgets('devices empty', (t) async {
    await shoot(
      t,
      'devices_empty',
      const CallOk([]),
      sizes: const [Size(390, 844)],
    );
  }, skip: linux);

  testWidgets('devices error', (t) async {
    await shoot(
      t,
      'devices_error',
      const CallFailed(
        dto.ConnectionState.failed(code: 'engine_locked', message: 'raw'),
      ),
      sizes: const [Size(390, 844)],
    );
  }, skip: linux);

  testWidgets('devices list 200 % text', (t) async {
    final link = FakeDaemonLink()
      ..nextDevices = CallOk([
        device(
          'b',
          name: 'A device with a very long name that goes on and on forever',
          thisDevice: true,
          sessions: [
            DeviceSessionDto(
              stream: 'ryujinx/botw',
              player: 'A player with a long name',
              game: 'botw',
              sinceMs: BigInt.from(ago(const Duration(minutes: 2))),
            ),
          ],
        ),
        device('a', name: 'Steam Deck'),
      ]);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    t.view.physicalSize = const Size(390, 844);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(
      harness(
        c,
        DevicesScreen(clock: () => now, onOpenSettings: () {}),
        scale: 2,
        width: 390,
        height: 844,
      ),
    );
    await t.pump();
    await t.pump();
    await expectLater(
      find.byType(DevicesScreen),
      matchesGoldenFile('goldens/devices_list.light.en.390x844.x2.png'),
    );
  }, skip: linux);
}
