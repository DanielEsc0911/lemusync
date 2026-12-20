import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/game_hero.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/design/tokens/size.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

import '../../support/fonts.dart';

final _h = File('test/fixtures/art/horizontal.png').absolute.path;
final _v = File('test/fixtures/art/vertical.png').absolute.path;

double _ratio(Color a, Color b) {
  final la = a.computeLuminance(), lb = b.computeLuminance();
  return (math.max(la, lb) + 0.05) / (math.min(la, lb) + 0.05);
}

Widget _app(
  Widget child, {
  LsColors colors = LsColors.light,
  double width = 900,
  double scale = 1,
  bool reduce = false,
}) => MaterialApp(
  theme: lsTheme(colors),
  localizationsDelegates: AppLocalizations.localizationsDelegates,
  supportedLocales: AppLocalizations.supportedLocales,
  home: MediaQuery(
    data: MediaQueryData(
      size: Size(width, 900),
      textScaler: TextScaler.linear(scale),
      disableAnimations: reduce,
    ),
    child: Scaffold(
      body: SingleChildScrollView(
        child: SizedBox(width: width, child: child),
      ),
    ),
  ),
);

GameHero _hero(String art, {VoidCallback? onFail, String? title = 'Zelda'}) =>
    GameHero(
      art: art,
      emulator: 'Dolphin',
      emulatorId: 'dolphin',
      title: title,
      onArtFailed: onFail,
      actions: [
        FilledButton(onPressed: () {}, child: const Text('Play')),
        TextButton(onPressed: () {}, child: const Text('Change image')),
      ],
    );

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('shows image, header title, mark, Play and Change image', (
    t,
  ) async {
    await t.pumpWidget(_app(_hero(_h)));
    await t.pump();
    expect(find.byKey(const ValueKey('game-hero-image')), findsOneWidget);
    expect(find.text('Zelda'), findsOneWidget);
    expect(find.text('Dolphin'), findsOneWidget);
    expect(find.text('Play'), findsOneWidget);
    expect(find.text('Change image'), findsOneWidget);
    expect(t.getSemantics(find.text('Zelda')).flagsCollection.isHeader, isTrue);
  });

  testWidgets('21:9 from breakpointMedium, 16:9 below, 320 cap', (t) async {
    expect(GameHero.heightFor(600), closeTo(600 / (21 / 9), 0.01));
    expect(GameHero.heightFor(500), closeTo(500 / (16 / 9), 0.01));
    expect(GameHero.heightFor(2000), 320);
    await t.pumpWidget(_app(_hero(_h), width: 400));
    await t.pump();
    expect(t.getSize(find.byType(GameHero)).height, closeTo(225, 1));
  });

  testWidgets('high contrast shows no image', (t) async {
    await t.pumpWidget(_app(_hero(_h), colors: LsColors.darkHighContrast));
    await t.pump();
    expect(find.byKey(const ValueKey('game-hero-image')), findsNothing);
    expect(find.text('Zelda'), findsOneWidget);
    await t.pumpWidget(_app(_hero(_h), colors: LsColors.lightHighContrast));
    await t.pump();
    expect(find.byKey(const ValueKey('game-hero-image')), findsNothing);
  });

  testWidgets('a broken file reports once and draws nothing', (t) async {
    var fails = 0;
    await t.pumpWidget(
      _app(_hero('test/fixtures/art/missing.png', onFail: () => fails++)),
    );
    await t.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 300)),
    );
    await t.pump();
    await t.pump();
    expect(fails, 1);
  });

  testWidgets('cacheWidth is quantised to 128 px', (t) async {
    await t.pumpWidget(_app(_hero(_h), width: 700));
    await t.pump();
    final img = t.widget<Image>(find.byKey(const ValueKey('game-hero-image')));
    final p = img.image as ResizeImage;
    expect(p.width! % 128, 0);
    expect(img.gaplessPlayback, isTrue);
  });

  testWidgets('fit: horizontal covers, vertical is contained', (t) async {
    PaintingBinding.instance.imageCache
      ..clear()
      ..clearLiveImages();
    await t.pumpWidget(_app(_hero(_h)));
    for (var i = 0; i < 20; i++) {
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 50)),
      );
      await t.pump();
    }
    expect(
      t.widget<Image>(find.byKey(const ValueKey('game-hero-image'))).fit,
      BoxFit.cover,
    );
    await t.pumpWidget(_app(_hero(_v)));
    for (var i = 0; i < 20; i++) {
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 50)),
      );
      await t.pump();
    }
    expect(
      t.widget<Image>(find.byKey(const ValueKey('game-hero-image'))).fit,
      BoxFit.contain,
    );
  });

  testWidgets('reduced motion skips the fade', (t) async {
    await t.pumpWidget(_app(_hero(_h), reduce: true));
    await t.pump();
    expect(find.byType(AnimatedOpacity), findsNothing);
  });

  testWidgets('image stays at banner height at 200 % text', (t) async {
    await t.pumpWidget(
      _app(
        _hero(_h, title: 'A very long game title that wraps'),
        width: 360,
        scale: 2,
      ),
    );
    await t.pump();
    final h = GameHero.heightFor(360);
    expect(t.getSize(find.byKey(const ValueKey('game-hero-image'))).height, h);
    expect(t.getSize(find.byType(GameHero)).height, greaterThan(h));
  });

  testWidgets('Play and Change image meet the touch target', (t) async {
    await t.pumpWidget(_app(_hero(_h)));
    await t.pump();
    for (final label in ['Play', 'Change image']) {
      final size = t.getSize(
        find.ancestor(
          of: find.text(label),
          matching: find.byWidgetPredicate((w) => w is ButtonStyleButton),
        ),
      );
      expect(size.height, greaterThanOrEqualTo(LsSize.target));
      expect(size.width, greaterThanOrEqualTo(LsSize.target));
    }
  });

  testWidgets('200 % text on a narrow banner does not overflow', (t) async {
    await t.pumpWidget(
      _app(
        _hero(_h, title: 'A very long game title that wraps'),
        width: 360,
        scale: 2,
      ),
    );
    await t.pump();
    expect(t.takeException(), isNull);
  });

  for (final (name, c) in [
    ('light', LsColors.light),
    ('dark', LsColors.dark),
  ]) {
    testWidgets('title contrast over the scrim, white and black art ($name)', (
      t,
    ) async {
      await t.pumpWidget(_app(_hero(_h), colors: c));
      await t.pump();
      final box = t.widget<ColoredBox>(
        find.byKey(const ValueKey('game-hero-text')),
      );
      for (final art in [Colors.white, Colors.black]) {
        final over = Color.alphaBlend(box.color, art);
        expect(
          _ratio(c.onSurface, over),
          greaterThanOrEqualTo(4.5),
          reason: '$name over $art',
        );
      }
    });
  }
}
