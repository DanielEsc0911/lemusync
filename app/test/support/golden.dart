import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

/// Renders [build] in light and dark, en and es, at each size, and compares
/// each to `goldens/<name>.<theme>.<locale>.<w>x<h>.png`.
Future<void> goldenMatrix(
  WidgetTester tester,
  String name,
  Widget Function() build, {
  List<Size> sizes = const [Size(390, 844), Size(900, 1000), Size(1400, 1000)],
  List<ImageProvider> precache = const [],
  List<Locale> locales = const [Locale('en'), Locale('es')],
  Future<void> Function(WidgetTester tester)? settle,
  Map<String, LsColors>? themes,
}) async {
  themes ??= const {'light': LsColors.light, 'dark': LsColors.dark};
  addTearDown(tester.view.reset);
  for (final MapEntry(key: theme, value: colors) in themes.entries) {
    for (final loc in locales) {
      final locale = loc.languageCode;
      for (final size in sizes) {
        // Keeps the file-image variants independent across the matrix: the test
        // binding would otherwise hand one variant's decoded image to the next.
        PaintingBinding.instance.imageCache
          ..clear()
          ..clearLiveImages();
        tester.view.physicalSize = size;
        tester.view.devicePixelRatio = 1;
        await tester.pumpWidget(
          MaterialApp(
            key: ValueKey('$theme.$locale.$size'),
            debugShowCheckedModeBanner: false,
            themeAnimationDuration: Duration.zero,
            theme: lsTheme(colors),
            locale: loc,
            localizationsDelegates: const [
              AppLocalizations.delegate,
              GlobalMaterialLocalizations.delegate,
              GlobalWidgetsLocalizations.delegate,
              GlobalCupertinoLocalizations.delegate,
            ],
            supportedLocales: AppLocalizations.supportedLocales,
            home: Builder(
              builder: (context) => MediaQuery(
                data: MediaQuery.of(context).copyWith(disableAnimations: true),
                child: Material(child: Center(child: build())),
              ),
            ),
          ),
        );
        for (final p in precache) {
          await tester.runAsync(
            () => precacheImage(p, tester.element(find.byType(Material).first)),
          );
        }
        await tester.pump();
        await settle?.call(tester);
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile(
            'goldens/$name.$theme.$locale.${size.width.toInt()}x${size.height.toInt()}.png',
          ),
        );
      }
    }
  }
}

/// Lets the file images on screen load for real (outside the fake clock) and
/// pumps until each has a frame, up to about five seconds.
Future<void> settleFileImages(WidgetTester tester) async {
  // The cache is keyed by the provider's resolved key, not the provider.
  final images = tester
      .widgetList<Image>(find.byType(Image))
      .where((i) => i.image is ResizeImage)
      .toList();
  final keys = await tester.runAsync(() async {
    final out = <Object>[];
    for (final i in images) {
      out.add(await i.image.obtainKey(ImageConfiguration.empty));
    }
    return out;
  });
  bool pending() {
    final cache = PaintingBinding.instance.imageCache;
    return (keys ?? const <Object>[]).any((k) {
      final st = cache.statusForKey(k);
      // A live entry exists from the start; it is loaded once not pending.
      return st.pending || (!st.live && !st.keepAlive);
    });
  }

  for (var i = 0; i < 50 && (i == 0 || pending()); i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();
  }
  // Paint the decoded frames.
  await tester.pump();
  await tester.pump();
}
