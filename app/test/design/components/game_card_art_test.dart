import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/emulator_mark.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

import '../../support/fonts.dart';

final _h = File('test/fixtures/art/horizontal.png').absolute.path;
final _v = File('test/fixtures/art/vertical.png').absolute.path;

Widget _app(Widget child) => MaterialApp(
  theme: lsTheme(LsColors.light),
  localizationsDelegates: const [
    AppLocalizations.delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
  ],
  supportedLocales: AppLocalizations.supportedLocales,
  home: Scaffold(
    body: Center(child: SizedBox(width: 320, child: child)),
  ),
);

GameCard _card({String? art}) => GameCard(
  title: 'Game',
  emulator: 'Dolphin',
  emulatorId: 'dolphin',
  art: art,
);

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('a card with art shows an Image with cacheWidth set', (t) async {
    t.view.devicePixelRatio = 2;
    addTearDown(t.view.reset);
    await t.pumpWidget(_app(_card(art: _h)));
    final img = t.widget<Image>(
      find.descendant(
        of: find.byKey(const ValueKey('game-card-art')),
        matching: find.byType(Image),
      ),
    );
    final provider = img.image as ResizeImage;
    final area = t.getSize(find.byKey(const ValueKey('game-card-art'))).width;
    expect(provider.width, ((area * 2) / 128).ceil() * 128);
    expect(img.gaplessPlayback, isTrue);
  });

  testWidgets('the fit follows the shown image', (t) async {
    // An earlier test left a load pending under the fake clock.
    PaintingBinding.instance.imageCache
      ..clear()
      ..clearLiveImages();
    BoxFit fit() => t
        .widget<Image>(
          find.descendant(
            of: find.byKey(const ValueKey('game-card-art')),
            matching: find.byType(Image),
          ),
        )
        .fit!;
    await t.pumpWidget(_app(_card(art: _h)));
    for (var i = 0; i < 20; i++) {
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 50)),
      );
      await t.pump();
    }
    expect(fit(), BoxFit.cover);
    await t.pumpWidget(_app(_card(art: _v)));
    expect(fit(), BoxFit.contain);
    for (var i = 0; i < 20; i++) {
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 50)),
      );
      await t.pump();
    }
    expect(fit(), BoxFit.contain);
  });

  testWidgets('without art the placeholder shows the emulator mark', (t) async {
    await t.pumpWidget(_app(_card()));
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('game-card-art')),
        matching: find.byType(EmulatorMark),
      ),
      findsOneWidget,
    );
    // Only the mark's own asset image, never a file image.
    final images = t.widgetList<Image>(
      find.descendant(
        of: find.byKey(const ValueKey('game-card-art')),
        matching: find.byType(Image),
      ),
    );
    expect(
      images.where(
        (i) =>
            i.image is ResizeImage &&
            (i.image as ResizeImage).imageProvider is FileImage,
      ),
      isEmpty,
    );
  });

  testWidgets('a missing file falls back to the placeholder', (t) async {
    await t.pumpWidget(_app(_card(art: '/no/such/file.png')));
    await t.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await t.pump();
    expect(find.byType(EmulatorMark), findsWidgets);
  });

  testWidgets('cards with and without art are equally tall', (t) async {
    t.view.physicalSize = const Size(400, 1600);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(
      _app(
        Column(
          children: [
            KeyedSubtree(
              key: const ValueKey('a'),
              child: _card(art: _h),
            ),
            KeyedSubtree(key: const ValueKey('b'), child: _card()),
            KeyedSubtree(
              key: const ValueKey('c'),
              child: _card(art: _v),
            ),
          ],
        ),
      ),
    );
    final a = t.getSize(find.byKey(const ValueKey('a'))).height;
    expect(t.getSize(find.byKey(const ValueKey('b'))).height, a);
    expect(t.getSize(find.byKey(const ValueKey('c'))).height, a);
  });

  testWidgets('the image is decorative: the label is unchanged', (t) async {
    final h = t.ensureSemantics();
    await t.pumpWidget(_app(_card(art: _h)));
    expect(find.bySemanticsLabel(RegExp('^Game, Dolphin')), findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('game-card-art')),
        matching: find.byType(ExcludeSemantics),
      ),
      findsWidgets,
    );
    h.dispose();
  });
}
