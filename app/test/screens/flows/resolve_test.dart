import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/conflict_compare.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/screens/flows/resolve.dart';
import 'package:lemusync/screens/games/games_screen.dart';
import 'package:lemusync/screens/home/home_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../games/game_detail_test.dart' show history2;
import '../games/games_screen_test.dart' show entry;
import '../harness.dart';

HeadDto head(String v, String device, {int hours = 2}) => HeadDto(
  version: v,
  device: device,
  createdMs: ago(Duration(hours: hours)),
  files: 2,
  bytes: BigInt.from(1500000),
  changedFiles: 1,
);

ConflictDto conflict({String game = 'botw', String player = 'p0'}) =>
    ConflictDto(
      player: player,
      emulator: 'ryujinx',
      game: game,
      name: game == 'botw' ? 'Zelda' : 'Mario Kart',
      heads: [head('h1', 'deck'), head('h2', 'phone', hours: 5)],
    );

MovedDto moved() =>
    MovedDto(version: 'h1', files: 2, bytes: BigInt.from(1500000));

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  Future<void> boot(
    WidgetTester t,
    Widget home, {
    int count = 1,
    List<ConflictDto>? list,
    FolderPicker? picker,
  }) async {
    t.view.physicalSize = const Size(390, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link = FakeDaemonLink()
      ..nextConflicts = CallOk(list ?? [conflict()])
      ..nextResolve = CallOk(moved())
      ..nextHistory = CallOk(history2())
      ..nextLeases = const CallOk([]);
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      st: status(dto.StateDto.attention, lastSyncMs: 1, conflicts: count),
    );
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('botw', name: 'Zelda', streams: [0]),
            entry('mk8', name: 'Mario Kart'),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(harness(c, home, height: 900, picker: picker));
    await t.pump();
  }

  Future<void> keepFirst(WidgetTester t) async {
    await t.tap(find.text('Keep this one').first);
    await t.pumpAndSettle();
  }

  testWidgets('conflicts are fetched on the snapshot and when the count '
      'changes', (t) async {
    await boot(t, HomeScreen(clock: () => now));
    expect(link.calls.where((x) => x == 'conflicts'), hasLength(1));
    expect(c.state.conflicts.single.game, 'botw');
    link.emit(
      dto.LinkEvent.status(
        status(dto.StateDto.attention, lastSyncMs: 2, conflicts: 1),
      ),
    );
    await t.pump();
    expect(link.calls.where((x) => x == 'conflicts'), hasLength(1));
    link.nextConflicts = CallOk([conflict(), conflict(game: 'mk8')]);
    link.emit(
      dto.LinkEvent.status(
        status(dto.StateDto.attention, lastSyncMs: 3, conflicts: 2),
      ),
    );
    await t.pump();
    expect(link.calls.where((x) => x == 'conflicts'), hasLength(2));
    expect(c.state.conflicts, hasLength(2));
  });

  testWidgets('no conflicts in the status: nothing fetched, list empty', (
    t,
  ) async {
    await boot(t, HomeScreen(clock: () => now), count: 0);
    expect(link.calls, isNot(contains('conflicts')));
    expect(c.state.conflicts, isEmpty);
  });

  testWidgets('a stale answer does not overwrite a newer one', (t) async {
    await boot(t, HomeScreen(clock: () => now));
    link.nextConflicts = CallOk([conflict(game: 'mk8')]);
    link.emit(
      dto.LinkEvent.status(
        status(dto.StateDto.attention, lastSyncMs: 3, conflicts: 2),
      ),
    );
    await t.pump();
    expect(c.state.conflicts.single.game, 'mk8');
  });

  testWidgets('Home review opens the compare; choose, confirm, resolve', (
    t,
  ) async {
    await boot(t, HomeScreen(clock: () => now));
    await t.tap(find.text('Review'));
    await t.pumpAndSettle();
    expect(find.byType(ConflictCompare), findsOneWidget);
    expect(find.text('deck'), findsOneWidget);
    expect(find.text('phone'), findsOneWidget);
    await t.tap(find.text('Keep this one').first);
    await t.pumpAndSettle();
    expect(find.textContaining('stay in history'), findsOneWidget);
    // Cancel is the default focus.
    await t.tap(find.text('Keep this version'));
    await t.pumpAndSettle();
    expect(link.calls.where((x) => x.startsWith('resolve')), [
      'resolve p0 ryujinx botw h1',
    ]);
    expect(
      find.text('Resolved. The other versions stay in history.'),
      findsOneWidget,
    );
  });

  testWidgets('cancel sends nothing', (t) async {
    await boot(t, HomeScreen(clock: () => now));
    await t.tap(find.text('Review'));
    await t.pumpAndSettle();
    await t.tap(find.text('Keep this one').first);
    await t.pumpAndSettle();
    await t.tap(find.text('Cancel'));
    await t.pumpAndSettle();
    expect(link.calls.where((x) => x.startsWith('resolve')), isEmpty);
    expect(find.byType(ConflictCompare), findsOneWidget);
  });

  testWidgets('several conflicts open a list first', (t) async {
    await boot(
      t,
      HomeScreen(clock: () => now),
      count: 2,
      list: [
        conflict(),
        conflict(game: 'mk8'),
      ],
    );
    await t.tap(find.text('Review'));
    await t.pumpAndSettle();
    expect(find.byType(ConflictListPage), findsOneWidget);
    expect(find.text('Zelda'), findsOneWidget);
    await t.tap(find.text('Mario Kart'));
    await t.pumpAndSettle();
    expect(find.byType(ConflictCompare), findsOneWidget);
  });

  testWidgets('a failure shows its text and the CLI line off Android', (
    t,
  ) async {
    await boot(t, HomeScreen(clock: () => now));
    link.nextResolve = const CallFailed(
      dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
    );
    await t.tap(find.text('Review'));
    await t.pumpAndSettle();
    await t.tap(find.text('Keep this one').first);
    await t.pumpAndSettle();
    await t.tap(find.text('Keep this version'));
    await t.pumpAndSettle();
    expect(find.textContaining('lemusync conflicts'), findsOneWidget);
    expect(find.byType(ConflictCompare), findsOneWidget);
  });

  testWidgets('Android: no CLI lines, Apply message, folders refreshed', (
    t,
  ) async {
    await boot(
      t,
      HomeScreen(clock: () => now),
      picker: FakeFolderPicker(needsApply: true),
    );
    expect(find.text('lemusync conflicts'), findsNothing);
    await t.tap(find.text('Review'));
    await t.pumpAndSettle();
    await t.tap(find.text('Keep this one').first);
    await t.pumpAndSettle();
    await t.tap(find.text('Keep this version'));
    await t.pumpAndSettle();
    expect(find.textContaining('after you tap Apply'), findsOneWidget);
  });

  testWidgets('card shows attention only for the conflicted game', (t) async {
    await boot(t, GamesScreen(clock: () => now));
    expect(
      t.widgetList<GameCard>(find.byType(GameCard)).map((g) => g.status.name),
      containsAll(['attention', 'synced']),
    );
    final cards = t.widgetList<GameCard>(find.byType(GameCard)).toList();
    expect(cards.where((g) => g.status.name == 'attention'), hasLength(1));
  });

  testWidgets('game detail shows Resolve on the conflicted stream', (t) async {
    await boot(t, GamesScreen(clock: () => now));
    await t.tap(find.byType(GameCard).first);
    await t.pumpAndSettle();
    await t.tap(find.text('Resolve'));
    await t.pumpAndSettle();
    expect(find.byType(ConflictCompare), findsOneWidget);
    await keepFirst(t);
    expect(find.textContaining('stay in history'), findsOneWidget);
  });
}
