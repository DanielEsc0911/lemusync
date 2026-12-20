@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../../support/golden.dart' show settleFileImages;
import '../harness.dart';
import 'games_screen_test.dart' show entry;

VersionDto _v(String id, String device, Duration age, {bool head = false}) =>
    VersionDto(
      id: id,
      createdMs: BigInt.from(ago(age)),
      device: device,
      files: 3,
      bytes: BigInt.from(2400000),
      head: head,
      tookOver: false,
    );

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name, {
    required double width,
    required double height,
    required String locale,
    bool android = false,
    String? art,
  }) async {
    t.view.physicalSize = Size(width, height);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink()
      ..nextHistory = CallOk(
        HistoryDto(
          name: 'Zelda',
          versions: [
            _v('v3', 'deck', const Duration(minutes: 12), head: true),
            _v('v2', 'phone', const Duration(hours: 5)),
            _v('v1', 'laptop', const Duration(days: 2)),
          ],
          backups: const [],
        ),
      )
      ..nextLeases = CallOk([
        LeaseDto(
          player: 'p1',
          emulator: 'dolphin',
          game: 'botw',
          device: 'phone',
          renewedMs: ago(const Duration(minutes: 20)),
          live: false,
          ours: false,
        ),
      ])
      ..nextRestore = CallOk(
        MovedDto(version: 'v2', files: 3, bytes: BigInt.from(2400000)),
      );
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry(
              'botw',
              name: 'Zelda: Breath of the Wild',
              emulator: 'dolphin',
              art: art,
              streams: [
                ago(const Duration(minutes: 12)),
                ago(const Duration(hours: 5)),
              ],
            ),
            entry('mk8', name: 'Mario Kart 8 Deluxe', streams: [null]),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        GamesScreen(clock: () => now),
        width: width,
        height: height,
        locale: locale,
        picker: android ? FakeFolderPicker(needsApply: true) : null,
        disableAnimations: true,
      ),
    );
    await t.runAsync(
      () => precacheImage(
        const AssetImage('assets/emulators/dolphin.png'),
        t.element(find.byType(Scaffold).first),
      ),
    );
    await t.pump();
    await t.tap(find.byType(GameCard).first);
    await t.pumpAndSettle();
    if (art != null) {
      await settleFileImages(t);
      // The hero image is built after the route settles: decode it too.
      final hero = find.byKey(const ValueKey('game-hero-image'));
      if (hero.evaluate().isNotEmpty) {
        final image = t.widget<Image>(hero).image;
        await t.runAsync(() => precacheImage(image, t.element(hero)));
      }
      // The shape probe is a second, smaller decode.
      for (var i = 0; i < 10; i++) {
        await t.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 50)),
        );
        await t.pump();
      }
      // Let the image fade in finish.
      await t.pumpAndSettle();
    }
    if (android) {
      await t.tap(find.text('Restore').first);
      await t.pumpAndSettle();
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Restore'),
        ),
      );
      await t.pumpAndSettle();
    }
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/$name.png'),
    );
  }

  for (final (w, h) in [(390.0, 844.0), (1400.0, 900.0)]) {
    for (final loc in ['en', 'es']) {
      testWidgets('game detail $w $loc', (t) async {
        await shoot(
          t,
          'game_detail.light.$loc.${w.toInt()}x${h.toInt()}',
          width: w,
          height: h,
          locale: loc,
        );
      }, skip: !Platform.isLinux);
    }
  }

  testWidgets('game detail android', (t) async {
    await shoot(
      t,
      'game_detail.android.light.en.390x844',
      width: 390,
      height: 844,
      locale: 'en',
      android: true,
    );
  }, skip: !Platform.isLinux);

  for (final (w, h) in [(390.0, 844.0), (1400.0, 900.0)]) {
    testWidgets('game detail art $w', (t) async {
      await shoot(
        t,
        'game_detail_art.light.en.${w.toInt()}x${h.toInt()}',
        width: w,
        height: h,
        locale: 'en',
        art: File('test/fixtures/art/horizontal.png').absolute.path,
      );
    }, skip: !Platform.isLinux);
  }
}
