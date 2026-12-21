@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/app_scope.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../../support/golden.dart';
import '../harness.dart';
import 'games_screen_test.dart' show entry;

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name,
    List<Size> sizes, {
    String query = '',
    double scale = 1,
  }) async {
    final link = FakeDaemonLink();
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('botw', name: 'Zelda: Breath of the Wild'),
            entry('smo', name: 'Super Mario Odyssey'),
          ],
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
          child: MediaQuery(
            data: MediaQuery.of(context)
                .copyWith(textScaler: TextScaler.linear(scale)),
            child: SizedBox.fromSize(
              size: MediaQuery.sizeOf(context),
              child: GamesScreen(clock: () => now),
            ),
          ),
        ),
      ),
      sizes: sizes,
      locales: scale == 1
          ? const [Locale('en'), Locale('es')]
          : const [Locale('en')],
      themes: scale == 1 ? null : const {'light': LsColors.light},
      settle: query.isEmpty
          ? null
          : (t) async {
              await t.enterText(find.byType(TextField), query);
              await t.pumpAndSettle();
            },
    );
  }

  testWidgets('toolbar wide', (t) async {
    await shoot(t, 'games_toolbar', const [Size(900, 300)]);
  }, skip: !Platform.isLinux);

  testWidgets('toolbar narrow', (t) async {
    await shoot(t, 'games_toolbar', const [Size(390, 360)]);
  }, skip: !Platform.isLinux);

  testWidgets('toolbar at 200 % text, narrow and wide', (t) async {
    await shoot(t, 'games_toolbar_200', const [
      Size(390, 420),
      Size(900, 360),
    ], scale: 2);
  }, skip: !Platform.isLinux);

  testWidgets('empty search result', (t) async {
    await shoot(t, 'games_search_none', const [Size(390, 500)], query: 'zzz');
  }, skip: !Platform.isLinux);
}
