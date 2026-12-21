import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/app_shell.dart';
import 'package:lemusync/app/destination.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/tokens/size.g.dart';
import 'package:lemusync/screens/games/games_screen.dart';
import 'package:lemusync/screens/games/games_toolbar.dart';
import 'package:lemusync/screens/games/games_view.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';
import 'games_screen_test.dart' show entry;

void main() {
  setUpAll(loadBrandFonts);
  const searchKey = ValueKey('games-search');
  const sortKey = ValueKey('games-sort');

  Future<AppController> boot(WidgetTester t, Widget Function() child) async {
    t.view.physicalSize = const Size(900, 800);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('a', name: 'Alpha'),
            entry('b', name: 'Beta'),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(harness(c, child(), width: 900));
    await t.pump();
    return c;
  }

  Widget shell(Destination current) => AppShell(
    current: current,
    onSelect: (_) {},
    body: GamesScreen(clock: () => now),
  );

  bool searchFocused(WidgetTester t) =>
      t.widget<EditableText>(find.byType(EditableText)).focusNode.hasFocus;

  Future<void> ctrlF(WidgetTester t) async {
    await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.keyF);
    await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await t.pump();
  }

  group('Ctrl+F', () {
    testWidgets('focuses search from a fresh Games screen', (t) async {
      await boot(t, () => shell(Destination.games));
      expect(searchFocused(t), isFalse);
      await ctrlF(t);
      expect(searchFocused(t), isTrue);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('focuses search after focus sits on the nav rail', (t) async {
      await boot(t, () => shell(Destination.games));
      Focus.of(t.element(find.byIcon(Destination.home.icon))).requestFocus();
      await t.pump();
      expect(searchFocused(t), isFalse);
      await ctrlF(t);
      expect(searchFocused(t), isTrue);
    }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

    testWidgets('Cmd+F on macOS', (t) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
      await boot(t, () => shell(Destination.games));
      await t.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await t.sendKeyEvent(LogicalKeyboardKey.keyF);
      await t.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await t.pump();
      expect(searchFocused(t), isTrue);
    }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

    testWidgets('does nothing on another destination', (t) async {
      await boot(t, () => shell(Destination.home));
      await ctrlF(t);
      expect(searchFocused(t), isFalse);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('no binding on Android', (t) async {
      await boot(t, () => shell(Destination.games));
      await ctrlF(t);
      expect(searchFocused(t), isFalse);
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));
  });

  group('toolbar', () {
    testWidgets('Tab reaches search, then sort, then the first card', (
      t,
    ) async {
      await boot(t, () => GamesScreen(clock: () => now));
      bool inside(Key key) {
        var found = false;
        FocusManager.instance.primaryFocus?.context?.visitAncestorElements((e) {
          if (e.widget.key == key) found = true;
          return !found;
        });
        return found;
      }

      bool inCard() {
        var found = false;
        FocusManager.instance.primaryFocus?.context?.visitAncestorElements((e) {
          if (e.widget is GameCard) found = true;
          return !found;
        });
        return found;
      }

      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      expect(searchFocused(t), isTrue);
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      expect(inside(sortKey), isTrue);
      var tabs = 0;
      while (!inCard() && tabs++ < 3) {
        await t.sendKeyEvent(LogicalKeyboardKey.tab);
        await t.pump();
      }
      expect(inCard(), isTrue);
    });

    testWidgets('field and sort button are at least LsSize.target tall', (
      t,
    ) async {
      await boot(t, () => GamesScreen(clock: () => now));
      expect(
        t.getSize(find.byKey(searchKey)).height,
        greaterThanOrEqualTo(LsSize.target),
      );
      expect(
        t.getSize(find.byKey(sortKey)).height,
        greaterThanOrEqualTo(LsSize.target),
      );
    });

    testWidgets('sort button is a labelled button with a chevron', (t) async {
      final h = t.ensureSemantics();
      await boot(t, () => GamesScreen(clock: () => now));
      expect(find.text('Sort: Needs attention first'), findsOneWidget);
      expect(
        t.getSemantics(find.byKey(sortKey)),
        matchesSemantics(
          label: 'Sort: Needs attention first',
          isButton: true,
          hasTapAction: true,
          hasFocusAction: true,
          isFocusable: true,
          hasExpandedState: true,
          tooltip: 'Sort: Needs attention first',
        ),
      );
      h.dispose();
    });

    Future<(TextEditingController, List<LogicalKeyboardKey>)> bar(
      WidgetTester t,
      String text,
    ) async {
      final c = TextEditingController(text: text);
      addTearDown(c.dispose);
      final f = FocusNode();
      addTearDown(f.dispose);
      final seen = <LogicalKeyboardKey>[];
      final app = AppController(FakeDaemonLink());
      addTearDown(app.dispose);
      await t.pumpWidget(
        harness(
          app,
          Focus(
            onKeyEvent: (_, e) {
              if (e is KeyDownEvent) seen.add(e.logicalKey);
              return KeyEventResult.ignored;
            },
            child: GamesToolbar(
              search: c,
              searchFocus: f,
              sort: GamesSort.name,
              onQuery: (_) {},
              onClear: c.clear,
              onSort: (_) {},
            ),
          ),
        ),
      );
      await t.tap(find.byKey(searchKey));
      await t.pump();
      return (c, seen);
    }

    testWidgets('Esc with text clears it and is handled', (t) async {
      final (c, seen) = await bar(t, 'abc');
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      expect(c.text, '');
      expect(seen, isNot(contains(LogicalKeyboardKey.escape)));
    });

    testWidgets('Esc with an empty field propagates', (t) async {
      final (_, seen) = await bar(t, '');
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      expect(seen, contains(LogicalKeyboardKey.escape));
    });
  });
}
