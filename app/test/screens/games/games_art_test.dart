import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/art_model.dart';
import 'package:lemusync/bridge/link/config_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/components/ls_banner.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';
import 'games_screen_test.dart' show entry;

final _art = File('test/fixtures/art/horizontal.png').absolute.path;

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;

  /// [download] is the stored `art.download`: null = unset.
  Future<AppController> open(
    WidgetTester t, {
    String? download,
    List<dto.GameEntry>? games,
  }) async {
    t.view.physicalSize = const Size(900, 800);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link = FakeDaemonLink();
    link.nextConfigGetMissing = const CallOk(ConfigValueDto(json: 'null'));
    if (download != null) link.configValues['art.download'] = download;
    link.nextConfigSet = const CallOk(null);
    link.nextArtFetch = const CallOk(
      ArtFetchDto(fetched: 0, missing: 0, failed: 0),
    );
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: games ?? [entry('a', name: 'A'), entry('b', name: 'B')],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(c, GamesScreen(clock: () => now), width: 900, height: 800),
    );
    await t.pump();
    await t.pump();
    return c;
  }

  testWidgets('cards with and without art are equally tall in one grid', (
    t,
  ) async {
    await open(
      t,
      download: 'true',
      games: [
        entry('a', name: 'A', art: _art),
        entry('b', name: 'B'),
      ],
    );
    final sizes = t
        .widgetList(find.byType(GameCard))
        .map((w) => t.getSize(find.byWidget(w)).height);
    expect(sizes.toSet().length, 1);
  });

  testWidgets('the tint follows emulator/key, not the name', (t) async {
    final keys = [for (var i = 0; i < 6; i++) 'KEY$i'];
    await open(t, games: [for (final k in keys) entry(k, name: 'Same')]);
    final tints = <Color>{};
    final cards = find.byType(GameCard);
    expect(cards, findsNWidgets(keys.length));
    for (var i = 0; i < keys.length; i++) {
      final recess = find.descendant(
        of: cards.at(i),
        matching: find.byKey(const ValueKey('game-card-art')),
      );
      final box = t.widget<ColoredBox>(
        find.descendant(of: recess, matching: find.byType(ColoredBox)).first,
      );
      final want = artTint(
        Theme.of(t.element(recess)).extension<LsColors>()!,
        artTintIndex('ryujinx', keys[i]),
      );
      expect(box.color, want);
      tints.add(box.color);
    }
    expect(tints.length, greaterThan(1));
  });

  group('opt-in banner', () {
    testWidgets('shows when unset; Turn on writes true and fetches', (t) async {
      await open(t);
      expect(find.byType(LsBanner), findsOneWidget);
      await t.tap(find.text('Turn on'));
      await t.pump();
      await t.pump();
      expect(link.calls, contains('config_set art.download true'));
      expect(link.calls.where((c) => c.startsWith('art_fetch')), hasLength(1));
      expect(find.text('Turn on'), findsNothing);
    });

    testWidgets('Not now writes false and fetches nothing', (t) async {
      await open(t);
      await t.tap(find.text('Not now'));
      await t.pump();
      expect(link.calls, contains('config_set art.download false'));
      expect(link.calls.where((c) => c.startsWith('art_fetch')), isEmpty);
      expect(find.text('Not now'), findsNothing);
    });

    for (final v in ['true', 'false']) {
      testWidgets('does not show when art.download is $v', (t) async {
        await open(t, download: v);
        expect(find.text('Not now'), findsNothing);
      });
    }
  });

  testWidgets('download on: artFetch runs once and nothing refetched at 0', (
    t,
  ) async {
    await open(t, download: 'true');
    expect(link.calls.where((c) => c.startsWith('art_fetch')), hasLength(1));
    expect(link.gamesCalls, 0);
  });

  testWidgets('download on: games are refetched when something was fetched', (
    t,
  ) async {
    link = FakeDaemonLink();
    t.view.physicalSize = const Size(900, 800);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link.configValues['art.download'] = 'true';
    link.nextArtFetch = const CallOk(
      ArtFetchDto(fetched: 2, missing: 0, failed: 0),
    );
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced));
    await t.pumpWidget(
      harness(c, GamesScreen(clock: () => now), width: 900, height: 800),
    );
    await t.pump();
    await t.pump();
    expect(link.calls.where((c) => c.startsWith('art_fetch')), hasLength(1));
    expect(link.gamesCalls, 1);
  });

  testWidgets('a failing artFetch stays quiet', (t) async {
    link = FakeDaemonLink();
    t.view.physicalSize = const Size(900, 800);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link.configValues['art.download'] = 'true';
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced));
    await t.pumpWidget(
      harness(c, GamesScreen(clock: () => now), width: 900, height: 800),
    );
    await t.pump();
    await t.pump();
    expect(t.takeException(), isNull);
  });
}
