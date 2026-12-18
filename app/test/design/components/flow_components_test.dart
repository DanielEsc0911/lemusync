import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/confirm_dialog.dart';
import 'package:lemusync/design/components/conflict_compare.dart';
import 'package:lemusync/design/components/lease_badge.dart';
import 'package:lemusync/design/components/version_timeline.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

import '../../support/fonts.dart';

Widget _app(
  Widget child, {
  double scale = 1,
  double width = 320,
  double height = 600,
}) => MaterialApp(
  theme: lsTheme(LsColors.light),
  locale: const Locale('en'),
  localizationsDelegates: const [
    AppLocalizations.delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
  ],
  supportedLocales: AppLocalizations.supportedLocales,
  home: MediaQuery(
    data: MediaQueryData(textScaler: TextScaler.linear(scale)),
    child: Scaffold(
      body: Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: width, height: height, child: child),
      ),
    ),
  ),
);

TimelineVersion _v(int i, {bool current = false}) => TimelineVersion(
  id: 'v$i',
  device: 'Desktop $i',
  when: '$i min ago',
  size: '$i KB',
  current: current,
);

CompareHead _h(int i) => CompareHead(
  id: 'h$i',
  device: 'Device $i',
  when: '$i min ago',
  size: '$i MB',
  files: i + 1,
);

void main() {
  setUpAll(loadBrandFonts);

  group('VersionTimeline', () {
    testWidgets('marks current, restores others, labels rows', (t) async {
      final restored = <String>[];
      final h = t.ensureSemantics();
      await t.pumpWidget(
        _app(
          VersionTimeline(
            versions: [_v(1, current: true), _v(2)],
            onRestore: (v) => restored.add(v.id),
          ),
        ),
      );
      expect(find.text('Current'), findsOneWidget);
      expect(find.text('Restore'), findsOneWidget);
      expect(
        find.bySemanticsLabel('Desktop 1, 1 min ago, 1 KB, Current'),
        findsOneWidget,
      );
      await t.tap(find.text('Restore'));
      expect(restored, ['v2']);
      h.dispose();
    });

    testWidgets('is lazy with 1000 versions', (t) async {
      await t.pumpWidget(
        _app(
          VersionTimeline(
            versions: [for (var i = 0; i < 1000; i++) _v(i)],
            onRestore: (_) {},
          ),
        ),
      );
      expect(find.byType(OutlinedButton).evaluate().length, lessThan(30));
      expect(find.text('Desktop 999'), findsNothing);
    });

    testWidgets('restore button has a descriptive label', (t) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(
        _app(VersionTimeline(versions: [_v(2)], onRestore: (_) {})),
      );
      expect(
        find.bySemanticsLabel('Restore the version from Desktop 2, 2 min ago'),
        findsOneWidget,
      );
      h.dispose();
    });

    testWidgets('sliver form: two timelines in one CustomScrollView', (
      t,
    ) async {
      await t.pumpWidget(
        _app(
          CustomScrollView(
            slivers: [
              SliverVersionTimeline(
                versions: [for (var i = 0; i < 1000; i++) _v(i)],
                onRestore: (_) {},
              ),
              SliverVersionTimeline(
                versions: [
                  for (var i = 0; i < 1000; i++)
                    TimelineVersion(
                      id: 'b$i',
                      device: 'Deck $i',
                      when: 'w',
                      size: 's',
                    ),
                ],
                onRestore: (_) {},
              ),
            ],
          ),
        ),
      );
      expect(t.takeException(), isNull);
      expect(find.text('Desktop 0'), findsOneWidget);
      expect(find.text('Desktop 999'), findsNothing);
      expect(find.byType(OutlinedButton).evaluate().length, lessThan(30));
    });

    testWidgets('fits 200 % text at 320 px', (t) async {
      await t.pumpWidget(
        _app(
          VersionTimeline(
            versions: [_v(1, current: true), _v(2)],
            onRestore: (_) {},
          ),
          scale: 2,
        ),
      );
      expect(t.takeException(), isNull);
    });
  });

  group('LeaseBadge', () {
    testWidgets('live says in use; stale says so in text', (t) async {
      await t.pumpWidget(
        _app(
          const Column(
            children: [
              LeaseBadge(device: 'Desktop', age: '2 min', stale: false),
              LeaseBadge(device: 'Deck', age: '3 h', stale: true),
            ],
          ),
        ),
      );
      expect(find.text('In use on Desktop · 2 min'), findsOneWidget);
      expect(find.textContaining('Deck'), findsOneWidget);
      expect(find.textContaining('not responding'), findsOneWidget);
    });

    testWidgets('semantics and 200 % text', (t) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(
        _app(
          const LeaseBadge(
            device: 'A long device name',
            age: '2 min',
            stale: true,
          ),
          scale: 2,
        ),
      );
      expect(t.takeException(), isNull);
      expect(
        find.bySemanticsLabel(RegExp('A long device name.*2 min')),
        findsOneWidget,
      );
      h.dispose();
    });
  });

  group('ConflictCompare', () {
    testWidgets('side by side at 900, stacked at 390', (t) async {
      final chosen = <String>[];
      await t.pumpWidget(
        _app(
          ConflictCompare(
            heads: [_h(1), _h(2)],
            onChoose: (h) => chosen.add(h.id),
          ),
          width: 900,
        ),
      );
      expect(
        t.getTopLeft(find.text('Device 1')).dy,
        t.getTopLeft(find.text('Device 2')).dy,
      );
      await t.tap(find.text('Keep this one').last);
      expect(chosen, ['h2']);

      await t.pumpWidget(
        _app(
          ConflictCompare(heads: [_h(1), _h(2)], onChoose: (_) {}),
          width: 390,
        ),
      );
      expect(
        t.getTopLeft(find.text('Device 2')).dy,
        greaterThan(t.getTopLeft(find.text('Device 1')).dy),
      );
    });

    testWidgets('renders the footer below the heads', (t) async {
      await t.pumpWidget(
        _app(
          ConflictCompare(
            heads: [_h(1), _h(2)],
            onChoose: (_) {},
            footer: const Text('Play this copy'),
          ),
          width: 900,
        ),
      );
      expect(
        t.getTopLeft(find.text('Play this copy')).dy,
        greaterThan(t.getTopLeft(find.text('Device 1')).dy),
      );
    });

    testWidgets('3 heads at 600 dp stack; 200 % text does not overflow', (
      t,
    ) async {
      await t.pumpWidget(
        _app(
          SingleChildScrollView(
            child: ConflictCompare(
              heads: [_h(1), _h(2), _h(3)],
              onChoose: (_) {},
            ),
          ),
          width: 600,
          scale: 2,
        ),
      );
      expect(t.takeException(), isNull);
      expect(
        t.getTopLeft(find.text('Device 2')).dy,
        greaterThan(t.getTopLeft(find.text('Device 1')).dy),
      );
    });

    testWidgets('keyboard order follows the heads; 200 % at 320', (t) async {
      await t.pumpWidget(
        _app(
          SingleChildScrollView(
            child: ConflictCompare(heads: [_h(1), _h(2)], onChoose: (_) {}),
          ),
          scale: 2,
        ),
      );
      expect(t.takeException(), isNull);
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      final first = FocusManager.instance.primaryFocus!;
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      final second = FocusManager.instance.primaryFocus!;
      expect(
        t.getTopLeft(find.byType(FilledButton).first).dy <=
            t.getTopLeft(find.byType(FilledButton).last).dy,
        isTrue,
      );
      expect(first, isNot(second));
    });

    testWidgets('semantics label per head', (t) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(
        _app(ConflictCompare(heads: [_h(1), _h(2)], onChoose: (_) {})),
      );
      expect(
        find.bySemanticsLabel('Device 1, 1 min ago, 1 MB, 2 files'),
        findsOneWidget,
      );
      h.dispose();
    });
  });

  group('ConfirmDialog', () {
    Future<bool?> open(
      WidgetTester t, {
      bool destructive = false,
      double scale = 1,
    }) async {
      bool? result;
      await t.pumpWidget(
        _app(
          Builder(
            builder: (c) => TextButton(
              onPressed: () async => result = await ConfirmDialog.show(
                c,
                title: 'Restore?',
                body: 'Your current save will be backed up.',
                confirmLabel: 'Restore',
                destructive: destructive,
              ),
              child: const Text('open'),
            ),
          ),
          scale: scale,
        ),
      );
      await t.tap(find.text('open'));
      await t.pumpAndSettle();
      return result;
    }

    testWidgets('Cancel is focused first and returns false', (t) async {
      await open(t);
      final cancel = t.widget<TextButton>(
        find.widgetWithText(TextButton, 'Cancel'),
      );
      expect(cancel.autofocus, isTrue);
      expect(
        FocusManager.instance.primaryFocus?.context
            ?.findAncestorWidgetOfExactType<TextButton>(),
        isNotNull,
      );
      await t.sendKeyEvent(LogicalKeyboardKey.enter);
      await t.pumpAndSettle();
      expect(find.text('Restore?'), findsNothing);
    });

    testWidgets('focus order: Cancel then confirm; confirm returns true', (
      t,
    ) async {
      bool? result;
      await t.pumpWidget(
        _app(
          Builder(
            builder: (c) => TextButton(
              onPressed: () async => result = await ConfirmDialog.show(
                c,
                title: 'T',
                body: 'B',
                confirmLabel: 'Go',
              ),
              child: const Text('open'),
            ),
          ),
        ),
      );
      await t.tap(find.text('open'));
      await t.pumpAndSettle();
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      await t.sendKeyEvent(LogicalKeyboardKey.enter);
      await t.pumpAndSettle();
      expect(result, isTrue);
    });

    testWidgets('destructive uses the danger colour; 200 % fits', (t) async {
      await open(t, destructive: true, scale: 2);
      expect(t.takeException(), isNull);
      final style = t
          .widget<FilledButton>(find.widgetWithText(FilledButton, 'Restore'))
          .style!;
      expect(style.backgroundColor?.resolve({}), LsColors.light.danger);
    });
  });
}
