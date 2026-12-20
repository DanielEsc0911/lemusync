@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/tokens/space.g.dart';

import '../../support/fonts.dart';
import '../../support/golden.dart';

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('game_card_art', (t) async {
    final h = File('test/fixtures/art/horizontal.png').absolute.path;
    final v = File('test/fixtures/art/vertical.png').absolute.path;
    GameCard card(String title, String? art) => GameCard(
      title: title,
      emulator: 'Dolphin',
      emulatorId: 'dolphin',
      art: art,
      lastSynced: '2 min ago',
      onPlay: () {},
    );
    await goldenMatrix(
      t,
      'game_card_art',
      () => Padding(
        padding: const EdgeInsets.all(LsSpace.lg),
        child: Wrap(
          spacing: LsSpace.md,
          runSpacing: LsSpace.md,
          children: [
            SizedBox(width: 280, child: card('Horizontal art', h)),
            SizedBox(width: 280, child: card('Vertical art', v)),
            SizedBox(width: 280, child: card('No art', null)),
          ],
        ),
      ),
      sizes: const [Size(960, 520)],
      locales: const [Locale('en')],
      settle: settleFileImages,
    );
  }, skip: !Platform.isLinux);
}
