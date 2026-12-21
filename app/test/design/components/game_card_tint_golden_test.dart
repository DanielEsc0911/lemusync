@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/design/tokens/space.g.dart';

import '../../support/fonts.dart';
import '../../support/golden.dart';

void main() {
  setUpAll(loadBrandFonts);

  GameCard card(String title, String key) => GameCard(
    title: title,
    emulator: 'Dolphin',
    emulatorId: 'dolphin',
    gameKey: key,
    lastSynced: '2 min ago',
    onPlay: () {},
  );

  Widget row({double scale = 1}) => MediaQuery(
    data: MediaQueryData(textScaler: TextScaler.linear(scale)),
    child: Padding(
      padding: const EdgeInsets.all(LsSpace.lg),
      child: Wrap(
        spacing: LsSpace.md,
        runSpacing: LsSpace.md,
        children: [
          SizedBox(width: 280, child: card('Metroid Prime', 'a1')),
          SizedBox(width: 280, child: card('Zelda', 'b2')),
          SizedBox(
            width: 280,
            child: card(
              'The Legend of Zelda: Echoes of the Wild Collector Edition',
              'c3',
            ),
          ),
          SizedBox(width: 280, child: card('Kirby', 'd4')),
          SizedBox(width: 280, child: card('Mario Kart', 'e5')),
          SizedBox(width: 280, child: card('Pikmin', 'f6')),
        ],
      ),
    ),
  );

  testWidgets('game_card_tint', (t) async {
    await goldenMatrix(
      t,
      'game_card_tint',
      row,
      sizes: const [Size(960, 900)],
      locales: const [Locale('en')],
      themes: const {
        'light': LsColors.light,
        'dark': LsColors.dark,
        'lightHighContrast': LsColors.lightHighContrast,
        'darkHighContrast': LsColors.darkHighContrast,
      },
    );
  }, skip: !Platform.isLinux);

  testWidgets('game_card_tint_200', (t) async {
    await goldenMatrix(
      t,
      'game_card_tint_200',
      () => row(scale: 2),
      sizes: const [Size(960, 1600)],
      locales: const [Locale('en')],
    );
  }, skip: !Platform.isLinux);
}
