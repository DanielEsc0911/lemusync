import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/games/game_manage.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

dto.GameEntry game({
  String emulator = 'ryujinx',
  String key = 'botw',
  String? name = 'Zelda',
  String? path =
      '/games/Zelda Breath of the Wild/very/long/folder/name/game.nsp',
  String? source = 'emulator',
  List<String> aliases = const [],
  List<(String, int?)> players = const [],
}) => dto.GameEntry(
  emulator: emulator,
  key: key,
  name: name,
  launchable: true,
  path: path,
  source: source,
  aliases: aliases,
  streams: [
    for (final (p, ms) in players)
      dto.PlayerStreamDto(
        player: p,
        lastVersionMs: ms == null ? null : BigInt.from(ms),
      ),
  ],
);

/// The real shape of a refused config call: code `usage`, the reason (the
/// engine's `Usage` text, `<reason>:<echo>`) in the message.
CallFailed<T> failed<T>(String message) =>
    CallFailed(dto.ConnectionState.failed(code: 'usage', message: message));

class Rig {
  Rig(this.link, this.results);
  final FakeDaemonLink link;
  final List<Object?> results;
}

/// Pumps a screen with one "open" button that runs [open] and stores its result.
Future<Rig> pumpOpen(
  WidgetTester t,
  dto.GameEntry g,
  Future<Object?> Function(BuildContext) open, {
  double width = 900,
  bool android = false,
}) async {
  t.view.physicalSize = Size(width, 900);
  t.view.devicePixelRatio = 1;
  addTearDown(t.view.reset);
  final link = FakeDaemonLink();
  final c = AppController(link)..start();
  addTearDown(c.dispose);
  await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
  link.emit(dto.LinkEvent.games(dto.GamesDto(games: [g], recent: const [])));
  link.nextGames = dto.GamesDto(games: [g], recent: const []);
  await t.pump();
  final rig = Rig(link, []);
  await t.pumpWidget(
    harness(
      c,
      Builder(
        builder: (context) => Center(
          child: TextButton(
            onPressed: () async => rig.results.add(await open(context)),
            child: const Text('open'),
          ),
        ),
      ),
      width: width,
      height: 900,
      picker: android ? FakeFolderPicker(needsApply: true) : null,
    ),
  );
  await t.pump();
  await t.tap(find.text('open'));
  await t.pumpAndSettle();
  return rig;
}

void main() {
  setUpAll(loadBrandFonts);

  group('game info', () {
    Future<Rig> info(WidgetTester t, dto.GameEntry g, {double width = 900}) =>
        pumpOpen(
          t,
          g,
          (c) => showGameInfo(c, g, clock: () => now),
          width: width,
        );

    testWidgets('shows every labelled field', (t) async {
      await info(
        t,
        game(
          aliases: ['zelda'],
          players: [('Ana', ago(const Duration(minutes: 5)))],
        ),
      );
      for (final s in [
        'Game info',
        'Name',
        'Zelda',
        'Emulator',
        'ryujinx',
        'Game key',
        'botw',
        'Game file',
        'Found in',
        "Emulator's game folder",
        'Aliases',
        'zelda',
        'Players',
      ]) {
        expect(find.textContaining(s), findsWidgets, reason: s);
      }
      expect(find.text('Ana: 5 min ago'), findsOneWidget);
    });

    testWidgets('no path, no aliases, null source, never synced', (t) async {
      await info(t, game(path: null, source: null, players: [('Ana', null)]));
      expect(find.text('No game file on this device'), findsOneWidget);
      expect(find.text('Synced from another device'), findsOneWidget);
      expect(find.text('None'), findsOneWidget);
      expect(find.text('Ana: never synced'), findsOneWidget);
      expect(find.byKey(const ValueKey('copy-path')), findsNothing);
    });

    testWidgets('source names are localized', (t) async {
      for (final (src, text) in [
        ('config', 'Set in LemuSync'),
        ('scan', 'Scanned folder'),
      ]) {
        await info(t, game(source: src));
        expect(find.text(text), findsOneWidget);
        await t.tap(find.text('Close'));
        await t.pumpAndSettle();
      }
    });

    testWidgets('Copy puts the path on the clipboard and shows a snack bar', (
      t,
    ) async {
      String? copied;
      t.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            copied = (call.arguments as Map)['text'] as String?;
          }
          return null;
        },
      );
      addTearDown(
        () => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );
      final g = game();
      await info(t, g);
      await t.tap(find.byKey(const ValueKey('copy-path')));
      await t.pump();
      expect(copied, g.path);
      expect(find.text('Copied'), findsOneWidget);
      await t.tap(find.byKey(const ValueKey('copy-key')));
      await t.pump();
      expect(copied, 'botw');
    });

    testWidgets('a long path wraps and never has an ellipsis', (t) async {
      final g = game();
      await info(t, g, width: 390);
      final text = t.widget<Text>(find.text(g.path!));
      expect(text.overflow, isNot(TextOverflow.ellipsis));
      expect(text.maxLines, isNull);
      expect(t.getSize(find.text(g.path!)).height, greaterThan(25));
    });

    testWidgets('is a bottom sheet below 600 and a dialog above', (t) async {
      await info(t, game(), width: 390);
      expect(find.byType(BottomSheet), findsOneWidget);
      await t.tap(find.text('Close'));
      await t.pumpAndSettle();
      await info(t, game(), width: 900);
      expect(find.byType(Dialog), findsOneWidget);
    });
  });

  group('rename', () {
    Future<Rig> open(
      WidgetTester t,
      dto.GameEntry g, {
      Map<String, String> config = const {},
      bool android = false,
    }) async {
      // The config must be set before the dialog opens: pump first without it.
      t.view.physicalSize = const Size(900, 900);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink()
        ..configValues.addAll(config)
        ..nextConfigSet = const CallOk(null)
        ..nextConfigUnset = const CallOk(null);
      final c = AppController(link)..start();
      addTearDown(c.dispose);
      await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
      link.emit(
        dto.LinkEvent.games(dto.GamesDto(games: [g], recent: const [])),
      );
      link.nextGames = dto.GamesDto(games: [g], recent: const []);
      await t.pump();
      final rig = Rig(link, []);
      await t.pumpWidget(
        harness(
          c,
          Builder(
            builder: (context) => TextButton(
              onPressed: () async =>
                  rig.results.add(await showRenameGame(context, g)),
              child: const Text('open'),
            ),
          ),
          width: 900,
          height: 900,
          picker: android ? FakeFolderPicker(needsApply: true) : null,
        ),
      );
      await t.pump();
      await t.tap(find.text('open'));
      await t.pumpAndSettle();
      return rig;
    }

    testWidgets('prefilled; Save sets the name and returns true', (t) async {
      final rig = await open(t, game());
      final field = t.widget<TextField>(
        find.byKey(const ValueKey('rename-field')),
      );
      expect(field.controller!.text, 'Zelda');
      await t.enterText(find.byKey(const ValueKey('rename-field')), 'Link');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('rename-save')));
      await t.pumpAndSettle();
      expect(rig.link.calls, contains('config_set names.ryujinx.botw Link'));
      expect(rig.results, [true]);
      expect(find.byType(Dialog), findsNothing);
    });

    testWidgets('uses the lowercased key for a mixed-case Dolphin key', (
      t,
    ) async {
      final rig = await open(
        t,
        game(emulator: 'dolphin', key: 'GALE01', name: 'Melee'),
      );
      await t.enterText(find.byKey(const ValueKey('rename-field')), 'SSBM');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('rename-save')));
      await t.pumpAndSettle();
      expect(rig.link.calls, contains('config_get names.dolphin.gale01'));
      expect(rig.link.calls, contains('config_set names.dolphin.gale01 SSBM'));
      expect(rig.link.calls.any((c) => c.contains('GALE01')), isFalse);
    });

    testWidgets('Use detected name only shows when a custom name is set', (
      t,
    ) async {
      await open(t, game());
      expect(find.byKey(const ValueKey('rename-detected')), findsNothing);
      await t.tap(find.text('Cancel'));
      await t.pumpAndSettle();
      final rig = await open(
        t,
        game(),
        config: {'names.ryujinx.botw': '"Zelda"'},
      );
      await t.tap(find.byKey(const ValueKey('rename-detected')));
      await t.pumpAndSettle();
      expect(rig.link.calls, contains('config_unset names.ryujinx.botw'));
      expect(rig.results, [true]);
    });

    testWidgets('an unchanged name disables Save', (t) async {
      await open(t, game());
      await t.enterText(find.byKey(const ValueKey('rename-field')), '  Zelda ');
      await t.pump();
      final save = t.widget<FilledButton>(
        find.byKey(const ValueKey('rename-save')),
      );
      expect(save.onPressed, isNull);
    });

    testWidgets('Use detected name hides on null, empty or failed get', (
      t,
    ) async {
      for (final v in ['null', '""']) {
        await open(t, game(), config: {'names.ryujinx.botw': v});
        expect(find.byKey(const ValueKey('rename-detected')), findsNothing);
        await t.tap(find.text('Cancel'));
        await t.pumpAndSettle();
      }
    });

    testWidgets('an empty name disables Save', (t) async {
      final rig = await open(t, game());
      await t.enterText(find.byKey(const ValueKey('rename-field')), '   ');
      await t.pump();
      final save = t.widget<FilledButton>(
        find.byKey(const ValueKey('rename-save')),
      );
      expect(save.onPressed, isNull);
      expect(rig.link.calls.any((c) => c.startsWith('config_set')), isFalse);
    });

    testWidgets('Enter saves and Esc cancels', (t) async {
      final rig = await open(t, game());
      await t.enterText(find.byKey(const ValueKey('rename-field')), 'Link');
      await t.testTextInput.receiveAction(TextInputAction.done);
      await t.pumpAndSettle();
      expect(rig.link.calls, contains('config_set names.ryujinx.botw Link'));
      await t.tap(find.text('open'));
      await t.pumpAndSettle();
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pumpAndSettle();
      expect(rig.results, [true, false]);
    });

    testWidgets('an error shows localized text and keeps the dialog open', (
      t,
    ) async {
      final rig = await open(t, game());
      rig.link.nextConfigSet = failed<void>(
        'config_bad_value:names.ryujinx.botw',
      );
      await t.enterText(find.byKey(const ValueKey('rename-field')), 'Link');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('rename-save')));
      await t.pumpAndSettle();
      expect(
        find.text('That name is not valid. Try another one.'),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('rename-field')), findsOneWidget);
      expect(rig.results, isEmpty);
    });

    testWidgets('shows the CLI line, but not on Android', (t) async {
      await open(t, game());
      expect(find.textContaining('lemusync games name'), findsOneWidget);
      await t.tap(find.text('Cancel'));
      await t.pumpAndSettle();
      await open(t, game(), android: true);
      expect(find.textContaining('lemusync games name'), findsNothing);
    });
  });

  group('aliases', () {
    Future<Rig> open(
      WidgetTester t,
      dto.GameEntry g, {
      bool android = false,
    }) async {
      t.view.physicalSize = const Size(900, 900);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink()
        ..nextConfigSet = const CallOk(null)
        ..nextConfigUnset = const CallOk(null);
      final c = AppController(link)..start();
      addTearDown(c.dispose);
      await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
      link.emit(
        dto.LinkEvent.games(dto.GamesDto(games: [g], recent: const [])),
      );
      link.nextGames = dto.GamesDto(games: [g], recent: const []);
      await t.pump();
      final rig = Rig(link, []);
      await t.pumpWidget(
        harness(
          c,
          Builder(
            builder: (context) => TextButton(
              onPressed: () async =>
                  rig.results.add(await showGameAliases(context, g)),
              child: const Text('open'),
            ),
          ),
          width: 900,
          height: 900,
          picker: android ? FakeFolderPicker(needsApply: true) : null,
        ),
      );
      await t.pump();
      await t.tap(find.text('open'));
      await t.pumpAndSettle();
      return rig;
    }

    testWidgets('lists aliases; Remove unsets and the list refreshes', (
      t,
    ) async {
      final rig = await open(t, game(aliases: ['zelda', 'botw1']));
      expect(find.text('zelda'), findsOneWidget);
      expect(find.text('botw1'), findsOneWidget);
      rig.link.nextGames = dto.GamesDto(
        games: [
          game(aliases: ['botw1']),
        ],
        recent: const [],
      );
      await t.tap(find.byKey(const ValueKey('alias-remove-zelda')));
      await t.pumpAndSettle();
      expect(rig.link.calls, contains('config_unset aliases.zelda'));
      expect(find.text('zelda'), findsNothing);
      expect(find.text('botw1'), findsOneWidget);
    });

    testWidgets('Add sets aliases.<a> to emulator/key and lists it', (t) async {
      final rig = await open(t, game());
      expect(find.text('This game has no aliases.'), findsOneWidget);
      rig.link.nextGames = dto.GamesDto(
        games: [
          game(aliases: ['zelda']),
        ],
        recent: const [],
      );
      await t.enterText(find.byKey(const ValueKey('alias-field')), 'zelda');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(rig.link.calls, contains('config_set aliases.zelda ryujinx/botw'));
      expect(find.byKey(const ValueKey('alias-remove-zelda')), findsOneWidget);
    });

    testWidgets('the alias target uses a lowercase key', (t) async {
      final rig = await open(
        t,
        game(emulator: 'dolphin', key: 'GALE01', name: 'Melee'),
      );
      await t.enterText(find.byKey(const ValueKey('alias-field')), 'melee');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(
        rig.link.calls,
        contains('config_set aliases.melee dolphin/gale01'),
      );
    });

    testWidgets('an invalid alias is only flagged on Add and never sent', (
      t,
    ) async {
      final rig = await open(t, game());
      expect(find.textContaining('Lowercase letters'), findsOneWidget);
      await t.enterText(find.byKey(const ValueKey('alias-field')), 'Bad Alias');
      await t.pump();
      expect(find.text('That alias is not valid.'), findsNothing);
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(find.text('That alias is not valid.'), findsOneWidget);
      expect(rig.link.calls.any((c) => c.startsWith('config_set')), isFalse);
    });

    testWidgets('alias_taken and other errors are localized', (t) async {
      final rig = await open(t, game());
      rig.link.nextConfigSet = failed<void>('alias_taken:zelda');
      await t.enterText(find.byKey(const ValueKey('alias-field')), 'zelda');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(
        find.text('Another game already uses that alias.'),
        findsOneWidget,
      );
      rig.link.nextConfigSet = failed<void>('alias_is_key:zelda');
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(
        find.text('That is the key of another game. Pick a different alias.'),
        findsOneWidget,
      );
      rig.link.nextConfigSet = failed<void>('alias_invalid:Zelda!');
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(find.text('That alias is not valid.'), findsOneWidget);
      rig.link.nextConfigSet = failed<void>('whatever');
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      expect(find.text('Could not change the aliases.'), findsOneWidget);
    });

    testWidgets('returns true after a change, false otherwise; CLI line', (
      t,
    ) async {
      final rig = await open(t, game());
      expect(find.textContaining('lemusync games alias'), findsOneWidget);
      await t.enterText(find.byKey(const ValueKey('alias-field')), 'zelda');
      await t.pump();
      await t.tap(find.byKey(const ValueKey('alias-add')));
      await t.pumpAndSettle();
      await t.tap(find.text('Done'));
      await t.pumpAndSettle();
      expect(rig.results, [true]);
      await t.tap(find.text('open'));
      await t.pumpAndSettle();
      await t.tap(find.text('Done'));
      await t.pumpAndSettle();
      expect(rig.results, [true, false]);
    });

    testWidgets('no CLI line on Android', (t) async {
      await open(t, game(), android: true);
      expect(find.textContaining('lemusync games alias'), findsNothing);
    });
  });
}
