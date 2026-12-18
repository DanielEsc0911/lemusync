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
import 'package:lemusync/bridge/link/play.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../games/game_detail_test.dart' show history2;
import '../games/games_screen_test.dart' show entry;
import '../harness.dart';

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name, {
    required double width,
    required double height,
    String locale = 'en',
    bool android = false,
  }) async {
    t.view.physicalSize = Size(width, height);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink()
      ..nextHistory = CallOk(history2())
      ..nextLeases = android
          ? CallOk([
              LeaseDto(
                player: 'p0',
                emulator: 'ryujinx',
                game: 'botw',
                device: 'deck',
                renewedMs: ago(const Duration(hours: 3)),
                live: false,
                ours: true,
              ),
            ])
          : const CallOk([]);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      st: status(
        dto.StateDto.synced,
        lastSyncMs: ago(const Duration(hours: 2)),
      ),
    );
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry(
              'botw',
              name: 'Zelda',
              streams: [ago(const Duration(hours: 2))],
            ),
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
    await t.pump();
    if (android) {
      await t.tap(find.byType(GameCard).first);
    } else {
      await t.tap(find.byType(IconButton).first);
    }
    await t.pump();
    await t.pump(const Duration(milliseconds: 600));
    if (!android) {
      link.plays.last.push(
        PlayUpdate.question(
          PlayQuestionDto.lease(
            by: 'phone',
            agoS: BigInt.from(300),
            stale: true,
          ),
        ),
      );
      await t.pump();
    }
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/$name.png'),
    );
  }

  for (final locale in ['en', 'es']) {
    for (final (w, h) in [(390.0, 844.0), (900.0, 700.0)]) {
      testWidgets('play lease question $locale $w', (t) async {
        await shoot(
          t,
          'play_lease.light.$locale.${w.toInt()}x${h.toInt()}',
          width: w,
          height: h,
          locale: locale,
        );
      }, skip: !Platform.isLinux);
    }
  }

  testWidgets('game detail android', (t) async {
    await shoot(
      t,
      'play_detail.android.light.en.390x844',
      width: 390,
      height: 844,
      android: true,
    );
  }, skip: !Platform.isLinux);
}
