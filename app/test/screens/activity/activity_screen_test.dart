import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/activity_list.dart';
import 'package:lemusync/design/components/ls_banner.dart';
import 'package:lemusync/screens/activity/activity_screen.dart';
import 'package:lemusync/screens/command_line.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

ActivityEntryDto e(
  ActivityKindDto kind, {
  required Duration ago_,
  String? game,
  String? player,
  String? code,
}) => ActivityEntryDto(
  tsMs: BigInt.from(ago(ago_)),
  kind: kind,
  game: game,
  player: player,
  code: code,
);

List<ActivityEntryDto> sample() => [
  e(
    ActivityKindDto.sync_,
    ago_: const Duration(minutes: 2),
    game: 'Zelda',
    player: 'Daniel',
  ),
  e(
    ActivityKindDto.conflict,
    ago_: const Duration(hours: 1),
    game: 'Mario Kart',
  ),
  e(
    ActivityKindDto.error,
    ago_: const Duration(hours: 3),
    code: 'backend_offline',
  ),
  e(ActivityKindDto.error, ago_: const Duration(hours: 4), code: 'weird_code'),
  e(ActivityKindDto.restore, ago_: const Duration(days: 1), game: 'Zelda'),
  e(ActivityKindDto.resolve, ago_: const Duration(days: 2), game: 'Mario Kart'),
];

void main() {
  setUpAll(loadBrandFonts);
  late FakeDaemonLink link;
  late AppController c;

  Future<void> pump(
    WidgetTester t, {
    CallResult<List<ActivityEntryDto>>? result,
    dto.ConnectionState connection = online,
    bool cached = true,
    String locale = 'en',
    double scale = 1,
  }) async {
    link = FakeDaemonLink()..nextActivity = result ?? CallOk(sample());
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      connection: connection,
      st: status(dto.StateDto.synced, lastSyncMs: 1),
    );
    await t.pumpWidget(
      harness(
        c,
        ActivityScreen(clock: () => now),
        locale: locale,
        scale: scale,
        height: 900,
      ),
    );
    await t.pump();
    await t.pump();
  }

  testWidgets('each kind renders its text, relative time, game and player', (
    t,
  ) async {
    await pump(t);
    expect(find.text('Synced'), findsOneWidget);
    expect(find.text('Conflict'), findsWidgets);
    expect(find.text('Restored'), findsWidgets);
    expect(find.text('Conflict resolved'), findsOneWidget);
    expect(find.text('Storage unreachable'), findsOneWidget);
    expect(find.textContaining('Zelda · Daniel'), findsOneWidget);
    expect(find.text('2 min ago'), findsOneWidget);
    expect(find.text('3 hours ago'), findsOneWidget);
    expect(find.textContaining('weird_code'), findsOneWidget);
    expect(find.byType(ActivityList), findsOneWidget);
  });

  testWidgets('the list is lazy', (t) async {
    await pump(
      t,
      result: CallOk([
        for (var i = 0; i < 300; i++)
          e(
            ActivityKindDto.sync_,
            ago_: Duration(minutes: i),
            game: 'G$i',
          ),
      ]),
    );
    expect(find.textContaining('G299'), findsNothing);
    expect(find.textContaining('G0'), findsWidgets);
  });

  testWidgets('a filter chip re-fetches with its kind', (t) async {
    await pump(t);
    await t.tap(find.widgetWithText(ChoiceChip, 'Conflict'));
    await t.pump();
    await t.pump();
    expect(link.calls.last, 'activity 100 - conflict');
    await t.tap(find.widgetWithText(ChoiceChip, 'All'));
    await t.pump();
    expect(link.calls.last, 'activity 100 - -');
  });

  testWidgets('five chips: All Sync Conflict Restore Error', (t) async {
    await pump(t);
    expect(find.byType(ChoiceChip), findsNWidgets(5));
    expect(find.widgetWithText(ChoiceChip, 'Restore'), findsOneWidget);
  });

  testWidgets('empty log explains and shows the CLI line', (t) async {
    await pump(t, result: const CallOk([]));
    expect(find.text('No activity yet'), findsOneWidget);
    expect(find.byType(CommandLine), findsOneWidget);
  });

  testWidgets('empty under a filter says so', (t) async {
    await pump(t);
    link.nextActivity = const CallOk([]);
    await t.tap(find.widgetWithText(ChoiceChip, 'Restore'));
    await t.pump();
    await t.pump();
    expect(find.text('Nothing matches this filter'), findsOneWidget);
    expect(find.byType(ChoiceChip), findsNWidgets(5));
  });

  testWidgets('error shows the code and Retry fetches again', (t) async {
    await pump(
      t,
      result: const CallFailed(
        dto.ConnectionState.failed(code: 'busy', message: 'raw'),
      ),
    );
    expect(find.text("Couldn't load activity"), findsOneWidget);
    expect(find.textContaining('busy'), findsOneWidget);
    expect(find.text('raw'), findsNothing);
    link.nextActivity = CallOk(sample());
    final before = link.calls.where((x) => x.startsWith('activity')).length;
    await t.tap(find.text('Try again'));
    await t.pump();
    await t.pump();
    expect(
      link.calls.where((x) => x.startsWith('activity')).length,
      before + 1,
    );
    expect(find.text('Synced'), findsOneWidget);
  });

  testWidgets('refetches when last_sync_ms changes, not on other status', (
    t,
  ) async {
    await pump(t);
    int fetches() => link.calls.where((x) => x.startsWith('activity')).length;
    final n = fetches();
    link.emit(
      dto.LinkEvent.status(status(dto.StateDto.syncing, lastSyncMs: 1)),
    );
    await t.pump();
    await t.pump();
    expect(fetches(), n);
    link.emit(dto.LinkEvent.status(status(dto.StateDto.synced, lastSyncMs: 2)));
    await t.pump();
    await t.pump();
    expect(fetches(), n + 1);
  });

  testWidgets('daemon gone: stale banner over the last list, no fetch', (
    t,
  ) async {
    await pump(t);
    final before = link.calls.length;
    link.emit(
      const dto.LinkEvent.snapshot(
        dto.Snapshot(connection: dto.ConnectionState.notRunning(), players: []),
      ),
    );
    await t.pump();
    await t.pump();
    expect(link.calls.length, before);
    // Cached state: the list stays under the stale banner, nothing is asked.
    expect(find.byType(LsBanner), findsOneWidget);
    expect(find.text('Synced'), findsOneWidget);
  });

  testWidgets('Spanish strings', (t) async {
    await pump(t, locale: 'es');
    expect(find.text('Sincronizado'), findsOneWidget);
    expect(find.text('hace 2 min'), findsOneWidget);
    expect(find.widgetWithText(ChoiceChip, 'Todo'), findsOneWidget);
  });

  testWidgets('200 % text does not overflow', (t) async {
    await pump(t, scale: 2);
    expect(t.takeException(), isNull);
  });

  testWidgets('rows are one semantics node each', (t) async {
    final h = t.ensureSemantics();
    await pump(t);
    expect(
      find.bySemanticsLabel(RegExp('^Synced, Zelda · Daniel, 2 min ago')),
      findsOneWidget,
    );
    h.dispose();
  });
}
