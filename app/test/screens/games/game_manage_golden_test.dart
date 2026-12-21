@Tags(['golden'])
library;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/games/game_manage.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';
import 'game_manage_test.dart' show game;

void main() {
  setUpAll(loadBrandFonts);

  final g = game(
    aliases: ['zelda', 'botw'],
    players: [('Ana', ago(const Duration(minutes: 5))), ('Luis', null)],
  );
  final opens = <String, Future<Object?> Function(BuildContext)>{
    'game_info': (c) => showGameInfo(c, g, clock: () => now),
    'game_rename': (c) => showRenameGame(c, g),
    'game_aliases': (c) => showGameAliases(c, g),
  };
  // name -> (theme, locale, size, scale)
  final variants = <String, (LsColors, String, Size, double)>{
    'light.en.900x800': (LsColors.light, 'en', const Size(900, 800), 1),
    'dark.en.900x800': (LsColors.dark, 'en', const Size(900, 800), 1),
    'light.es.900x800': (LsColors.light, 'es', const Size(900, 800), 1),
    'light.en.390x844': (LsColors.light, 'en', const Size(390, 844), 1),
    'light.en.390x844.x2': (LsColors.light, 'en', const Size(390, 844), 2),
  };
  for (final MapEntry(key: name, value: open) in opens.entries) {
    for (final MapEntry(key: v, value: (colors, locale, size, scale))
        in variants.entries) {
      testWidgets('$name $v', (t) async {
        t.view.physicalSize = size;
        t.view.devicePixelRatio = 1;
        addTearDown(t.view.reset);
        // The dialog route sits above the harness' MediaQuery, so scale the platform.
        t.platformDispatcher.textScaleFactorTestValue = scale;
        addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
        final link = FakeDaemonLink()
          ..configValues['names.ryujinx.botw'] = '"Zelda"'
          ..nextConfigSet = const CallOk(null);
        final c = AppController(link)..start();
        addTearDown(c.dispose);
        await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
        link.emit(
          dto.LinkEvent.games(dto.GamesDto(games: [g], recent: const [])),
        );
        await t.pump();
        await t.pumpWidget(
          harness(
            c,
            Builder(
              builder: (context) => TextButton(
                onPressed: () => open(context),
                child: const Text('open'),
              ),
            ),
            colors: colors,
            locale: locale,
            width: size.width,
            height: size.height,
            disableAnimations: true,
          ),
        );
        await t.pump();
        await t.tap(find.text('open'));
        await t.pumpAndSettle();
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/$name.$v.png'),
        );
      });
    }
  }
}
