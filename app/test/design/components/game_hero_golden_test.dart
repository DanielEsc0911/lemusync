@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/game_hero.dart';
import 'package:lemusync/design/tokens/colors.g.dart';

import '../../support/fonts.dart';
import '../../support/golden.dart';

void main() {
  setUpAll(loadBrandFonts);

  final h = File('test/fixtures/art/horizontal.png').absolute.path;
  final v = File('test/fixtures/art/vertical.png').absolute.path;

  Widget hero(String art, {double scale = 1}) => Builder(
    builder: (context) => MediaQuery(
      data: MediaQuery.of(context)
          .copyWith(textScaler: TextScaler.linear(scale)),
      child: SizedBox(
        width: MediaQuery.sizeOf(context).width,
        child: GameHero(
          art: art,
          emulator: 'Dolphin',
          emulatorId: 'dolphin',
          title: 'Zelda: Breath of the Wild',
          actions: [
            FilledButton(onPressed: () {}, child: const Text('Play')),
            TextButton.icon(
              onPressed: () {},
              icon: const Icon(Icons.image_outlined),
              label: const Text('Change image'),
            ),
          ],
          trailing: IconButton(
            tooltip: 'Close',
            onPressed: () {},
            icon: const Icon(Icons.close),
          ),
        ),
      ),
    ),
  );

  const sizes = [Size(390, 500), Size(1000, 500)];
  const en = [Locale('en')];

  testWidgets('game_hero horizontal', (t) async {
    await goldenMatrix(
      t,
      'game_hero_horizontal',
      () => hero(h),
      sizes: sizes,
      locales: en,
      settle: settleFileImages,
    );
  }, skip: !Platform.isLinux);

  testWidgets('game_hero vertical', (t) async {
    await goldenMatrix(
      t,
      'game_hero_vertical',
      () => hero(v),
      sizes: sizes,
      locales: en,
      settle: settleFileImages,
    );
  }, skip: !Platform.isLinux);

  testWidgets('game_hero high contrast', (t) async {
    await goldenMatrix(
      t,
      'game_hero_hc',
      () => hero(h),
      sizes: sizes,
      locales: en,
      themes: const {
        'lightHC': LsColors.lightHighContrast,
        'darkHC': LsColors.darkHighContrast,
      },
      settle: settleFileImages,
    );
  }, skip: !Platform.isLinux);

  testWidgets('game_hero 200 percent text', (t) async {
    await goldenMatrix(
      t,
      'game_hero_200',
      () => hero(h, scale: 2),
      sizes: const [Size(390, 700), Size(1000, 500)],
      locales: en,
      settle: settleFileImages,
    );
  }, skip: !Platform.isLinux);
}
