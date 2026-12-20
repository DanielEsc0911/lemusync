import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/activity_list.dart';
import 'package:lemusync/design/components/ls_banner.dart';
import 'package:lemusync/design/components/progress_ring.dart';
import 'package:lemusync/design/tokens/size.g.dart';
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
  late _HoldLink link;
  late AppController c;

  Future<void> pump(
    WidgetTester t, {
    CallResult<List<ActivityEntryDto>>? result,
    dto.ConnectionState connection = online,
    bool cached = true,
    String locale = 'en',
    double scale = 1,
    double width = 390,
    Completer<void>? hold,
    bool reduceMotion = false,
  }) async {
    t.view.physicalSize = Size(width, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link = _HoldLink()
      ..hold = hold
      ..nextActivity = result ?? CallOk(sample());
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
        width: width,
        height: 900,
        disableAnimations: reduceMotion,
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
    expect(find.text('Sync timed out'), findsNothing);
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

  testWidgets('four chips: All Sync Conflict Error (the kinds written)', (
    t,
  ) async {
    await pump(t);
    expect(find.byType(ChoiceChip), findsNWidgets(4));
    expect(find.widgetWithText(ChoiceChip, 'Restore'), findsNothing);
  });

  testWidgets('empty log explains and shows the CLI line', (t) async {
    await pump(t, result: const CallOk([]));
    expect(find.text('No activity yet'), findsOneWidget);
    expect(find.byType(CommandLine), findsOneWidget);
  });

  testWidgets('empty under a filter says so', (t) async {
    await pump(t);
    link.nextActivity = const CallOk([]);
    await t.tap(find.widgetWithText(ChoiceChip, 'Error'));
    await t.pump();
    await t.pump();
    expect(find.text('Nothing matches this filter'), findsOneWidget);
    expect(find.byType(ChoiceChip), findsNWidgets(4));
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

  int fetches() => link.calls.where((x) => x.startsWith('activity')).length;

  testWidgets('exactly one fetch on open', (t) async {
    await pump(t);
    await t.pump();
    expect(fetches(), 1);
  });

  testWidgets('first load shows a centred progress and no list', (t) async {
    final hold = Completer<void>();
    await pump(t, hold: hold);
    expect(find.byType(ProgressRing), findsOneWidget);
    expect(find.byType(ActivityList), findsNothing);
    hold.complete();
    await t.pump();
    await t.pump();
    expect(find.byType(ProgressRing), findsNothing);
    expect(find.byType(ActivityList), findsOneWidget);
  });

  testWidgets('reduce motion: a refetch dims the list with no moving bar', (
    t,
  ) async {
    await pump(t, reduceMotion: true);
    link.hold = Completer();
    await t.tap(find.widgetWithText(ChoiceChip, 'Sync'));
    await t.pump();
    expect(find.byType(LinearProgressIndicator), findsNothing);
    final dim = t.widget<Opacity>(
      find.ancestor(
        of: find.byType(ActivityList),
        matching: find.byType(Opacity),
      ),
    );
    expect(dim.opacity, lessThan(1));
    link.hold!.complete();
    await t.pump();
  });

  testWidgets('a filter change keeps the list dimmed under a thin progress', (
    t,
  ) async {
    await pump(t);
    expect(find.byType(LinearProgressIndicator), findsNothing);
    link.hold = Completer();
    await t.tap(find.widgetWithText(ChoiceChip, 'Sync'));
    await t.pump();
    expect(find.byType(LinearProgressIndicator), findsOneWidget);
    expect(find.text('Synced'), findsOneWidget);
    final dim = t.widget<Opacity>(
      find.ancestor(
        of: find.byType(ActivityList),
        matching: find.byType(Opacity),
      ),
    );
    expect(dim.opacity, lessThan(1));
    link.hold!.complete();
    await t.pump();
    await t.pump();
    expect(find.byType(LinearProgressIndicator), findsNothing);
    expect(
      t
          .widget<Opacity>(
            find.ancestor(
              of: find.byType(ActivityList),
              matching: find.byType(Opacity),
            ),
          )
          .opacity,
      1,
    );
  });

  testWidgets('coming back online refetches once', (t) async {
    await pump(t);
    final n = fetches();
    link.emit(
      const dto.LinkEvent.snapshot(
        dto.Snapshot(connection: dto.ConnectionState.notRunning(), players: []),
      ),
    );
    await t.pump();
    await t.pump();
    expect(fetches(), n);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    await t.pump();
    expect(fetches(), n + 1);
  });

  testWidgets('a failed refetch over a list shows a hint with Retry', (
    t,
  ) async {
    await pump(t);
    link.nextActivity = const CallFailed(
      dto.ConnectionState.failed(code: 'busy', message: 'raw'),
    );
    await t.tap(find.widgetWithText(ChoiceChip, 'Sync'));
    await t.pump();
    await t.pump();
    expect(
      find.text("Couldn't refresh. Showing the last list."),
      findsOneWidget,
    );
    expect(find.text('Synced'), findsOneWidget);
    link.nextActivity = CallOk(sample());
    await t.tap(find.text('Try again'));
    await t.pump();
    await t.pump();
    expect(find.textContaining("Couldn't refresh"), findsNothing);
  });

  testWidgets('only real error codes get their own title', (t) async {
    await pump(
      t,
      result: CallOk([
        for (final code in [
          'backend_auth',
          'backend_quota',
          'backend',
          'secrets_unavailable',
          'emulator_running',
          'sync_timeout',
        ])
          e(ActivityKindDto.error, ago_: const Duration(hours: 1), code: code),
      ]),
    );
    expect(find.text('Storage sign-in failed'), findsOneWidget);
    expect(find.text('Storage is full'), findsOneWidget);
    expect(find.text('Storage error'), findsOneWidget);
    expect(find.text('Secure storage unavailable'), findsOneWidget);
    expect(find.text('Emulator was still running'), findsOneWidget);
    expect(find.text('Error: sync_timeout'), findsOneWidget);
  });

  testWidgets('wide window: content is capped and centred, scrollbar at edge', (
    t,
  ) async {
    await pump(t, width: 1400);
    final chip = t.getTopLeft(find.widgetWithText(ChoiceChip, 'All'));
    expect(chip.dx, closeTo((1400 - LsSize.breakpointMedium) / 2 + 16, 1));
    final row = t.getRect(find.text('Synced'));
    expect(row.right, lessThanOrEqualTo((1400 + LsSize.breakpointMedium) / 2));
    expect(t.getSize(find.byType(ActivityList)).width, 1400);
  });

  testWidgets('wide window: empty state is capped too', (t) async {
    await pump(t, width: 1400, result: const CallOk([]));
    final box = t.getRect(find.text('No activity yet'));
    expect(box.width, lessThanOrEqualTo(LsSize.breakpointMedium));
    expect(box.center.dx, closeTo(700, 1));
  });

  testWidgets('Tab reaches the chips, then the rows', (t) async {
    await pump(t, width: 900);
    final order = <String>[];
    for (var i = 0; i < 6; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      final f = FocusManager.instance.primaryFocus;
      final ctx = f?.context;
      if (ctx == null) continue;
      if (ctx.findAncestorWidgetOfExactType<ChoiceChip>() != null) {
        order.add('chip');
      } else if (ctx.findAncestorWidgetOfExactType<ActivityList>() != null) {
        order.add('row');
      }
    }
    expect(order.take(4), everyElement('chip'));
    expect(order, contains('row'));
  });
}

class _HoldLink extends FakeDaemonLink {
  Completer<void>? hold;

  @override
  Future<CallResult<List<ActivityEntryDto>>> activity({
    int limit = 100,
    int? sinceMs,
    ActivityKindDto? kind,
  }) async {
    final r = await super.activity(limit: limit, sinceMs: sinceMs, kind: kind);
    await hold?.future;
    return r;
  }
}
