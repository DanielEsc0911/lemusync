@Tags(['golden'])
library;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/art_model.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/games/game_detail.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../../support/golden.dart';
import '../harness.dart';
import 'art_picker_test.dart' show failed, listing;
import 'games_screen_test.dart' show entry;

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name, {
    required ArtListingDto list,
    CallResult<void>? importResult,
    required LsColors colors,
    required String theme,
    required String locale,
    required Size size,
  }) async {
    t.view.physicalSize = size;
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    PaintingBinding.instance.imageCache
      ..clear()
      ..clearLiveImages();
    final link = FakeDaemonLink()
      ..nextHistory = const CallOk(
        HistoryDto(name: 'Zelda', versions: [], backups: []),
      )
      ..nextLeases = const CallOk([])
      ..nextArtFetch = const CallOk(
        ArtFetchDto(fetched: 0, missing: 0, failed: 0),
      )
      ..nextArtListing = CallOk(list)
      ..nextArtImport = importResult ?? const CallOk(null);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [entry('botw', name: 'Zelda')],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        GameDetail(
          emulator: 'ryujinx',
          gameKey: 'botw',
          clock: () => now,
          artChooser: () async => '/tmp/x.png',
        ),
        colors: colors,
        locale: locale,
        width: size.width,
        height: size.height,
        disableAnimations: true,
      ),
    );
    await t.pump();
    await t.tap(
      find.byTooltip(
        locale == 'es' ? 'Más opciones para Zelda' : 'More options for Zelda',
      ),
    );
    await t.pumpAndSettle();
    await t.tap(find.byType(MenuItemButton).first);
    await t.pumpAndSettle();
    if (importResult != null) {
      await t.tap(find.byType(OutlinedButton).first);
      await t.pumpAndSettle();
    }
    await settleFileImages(t);
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile(
        'goldens/$name.$theme.$locale.${size.width.toInt()}x${size.height.toInt()}.png',
      ),
    );
  }

  const sizes = [Size(390, 844), Size(900, 800)];
  final themes = {'light': LsColors.light, 'dark': LsColors.dark};
  final cases = <String, (ArtListingDto, CallResult<void>?)>{
    'art_picker': (listing(selected: 'gametdb-cover'), null),
    'art_picker_off': (const ArtListingDto(download: false, items: []), null),
    'art_picker_error': (listing(), failed<void>('art_too_large')),
  };
  for (final MapEntry(key: name, value: (list, imp)) in cases.entries) {
    for (final MapEntry(key: theme, value: colors) in themes.entries) {
      for (final locale in ['en', 'es']) {
        for (final size in sizes) {
          testWidgets('$name $theme $locale ${size.width}', (t) async {
            await shoot(
              t,
              name,
              list: list,
              importResult: imp,
              colors: colors,
              theme: theme,
              locale: locale,
              size: size,
            );
          });
        }
      }
    }
  }
}
