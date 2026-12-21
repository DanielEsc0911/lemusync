import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/screens/games/stream_section.dart';

import '../../support/fake_link.dart';
import '../harness.dart';

VersionDto _v(int i, {bool head = false}) => VersionDto(
  id: 'v$i',
  createdMs: BigInt.from(ago(Duration(hours: i + 1))),
  device: 'dev$i',
  files: 3,
  bytes: BigInt.from(2400000),
  head: head,
  tookOver: false,
);

/// [n] versions, newest first (`dev0` is the newest); [head] marks the head.
HistoryDto _history(int n, {int head = 0}) => HistoryDto(
  versions: [for (var i = 0; i < n; i++) _v(i, head: i == head)],
  backups: const [],
);

Widget _section(String player, HistoryDto h, [void Function(VersionDto)? r]) =>
    StreamSection(
      player: player,
      history: CallOk(h),
      lease: null,
      now: now,
      onRestore: r ?? (_) {},
      onRetry: () {},
    );

Future<void> _pump(
  WidgetTester t,
  List<Widget> sections, {
  bool reduce = false,
}) async {
  t.view.physicalSize = const Size(390, 3000);
  t.view.devicePixelRatio = 1;
  addTearDown(t.view.reset);
  final c = AppController(FakeDaemonLink());
  addTearDown(c.dispose);
  await t.pumpWidget(
    harness(
      c,
      CustomScrollView(slivers: sections),
      height: 3000,
      disableAnimations: reduce,
    ),
  );
  await t.pump();
}

Finder _dev(int i) => find.text('dev$i');
Finder _more(int n) => find.text('Show more ($n)');

void main() {
  testWidgets('1 or 2 versions: all shown, no button', (t) async {
    await _pump(t, [_section('Daniel', _history(2))]);
    expect(_dev(0), findsOneWidget);
    expect(_dev(1), findsOneWidget);
    expect(find.textContaining('Show'), findsNothing);
    await _pump(t, [_section('Daniel', _history(1))]);
    expect(find.textContaining('Show'), findsNothing);
  });

  testWidgets('3 versions: 2 rows, a peek, Show more (1)', (t) async {
    await _pump(t, [_section('Daniel', _history(3))]);
    expect(_dev(0), findsOneWidget);
    expect(_dev(1), findsOneWidget);
    expect(_dev(2), findsOneWidget, reason: 'the peek is built');
    expect(_more(1), findsOneWidget);
  });

  testWidgets('10 versions: Show more (8), tap shows all and Show less', (
    t,
  ) async {
    await _pump(t, [_section('Daniel', _history(10))]);
    expect(find.textContaining('dev'), findsNWidgets(3));
    expect(_more(8), findsOneWidget);
    await t.tap(_more(8));
    await t.pump();
    expect(find.textContaining('dev'), findsNWidgets(10));
    expect(find.text('Show less'), findsOneWidget);
    expect(find.textContaining('Show more'), findsNothing);
    await t.tap(find.text('Show less'));
    await t.pump();
    expect(find.textContaining('dev'), findsNWidgets(3));
  });

  testWidgets('the peek has no semantics and no Restore tap', (t) async {
    final h = t.ensureSemantics();
    final restored = <String>[];
    await _pump(t, [
      _section('Daniel', _history(10), (v) => restored.add(v.id)),
    ]);
    expect(find.bySemanticsLabel(RegExp('dev2')), findsNothing);
    expect(find.bySemanticsLabel(RegExp('dev1')), findsWidgets);
    // dev0 is the head (no Restore): Restore buttons are dev1 and the peek.
    final restore = find.text('Restore');
    expect(restore, findsNWidgets(2));
    await t.tap(restore.last, warnIfMissed: false);
    await t.pump();
    expect(restored, isEmpty);
    await t.tap(restore.first);
    await t.pump();
    expect(restored, ['v1']);
    h.dispose();
  });

  testWidgets('head 5th of 10: newest and head full, 2nd newest peeks', (
    t,
  ) async {
    await _pump(t, [_section('Daniel', _history(10, head: 4))]);
    expect(find.textContaining('dev'), findsNWidgets(3));
    expect(_dev(0), findsOneWidget);
    expect(_dev(4), findsOneWidget);
    expect(_dev(1), findsOneWidget);
    // Newest, head, then the peek.
    expect(t.getTopLeft(_dev(0)).dy, lessThan(t.getTopLeft(_dev(4)).dy));
    expect(t.getTopLeft(_dev(4)).dy, lessThan(t.getTopLeft(_dev(1)).dy));
    // N counts versions beyond the limit, like the plain case (10 - 2).
    expect(_more(8), findsOneWidget);
  });

  testWidgets('two players expand on their own', (t) async {
    await _pump(t, [
      _section('Daniel', _history(10)),
      _section('Ana', _history(10)),
    ]);
    expect(_more(8), findsNWidgets(2));
    await t.tap(_more(8).first);
    await t.pump();
    expect(find.text('Show less'), findsOneWidget);
    expect(_more(8), findsOneWidget);
  });

  testWidgets('50 versions build 3 rows until Show more', (t) async {
    await _pump(t, [_section('Daniel', _history(50))]);
    expect(find.textContaining('dev'), findsNWidgets(3));
    expect(_more(48), findsOneWidget);
  });

  testWidgets('no Opacity or ShaderMask in the collapsed history', (t) async {
    await _pump(t, [_section('Daniel', _history(10))]);
    expect(find.byType(Opacity), findsNothing);
    expect(find.byType(ShaderMask), findsNothing);
  });

  testWidgets('expands instantly under reduced motion', (t) async {
    await _pump(t, [_section('Daniel', _history(10))], reduce: true);
    await t.tap(_more(8));
    await t.pump();
    expect(find.textContaining('dev'), findsNWidgets(10));
  });

  testWidgets('history shrinking to 2 resets the expanded state', (t) async {
    await _pump(t, [_section('Daniel', _history(10))]);
    await t.tap(_more(8));
    await t.pump();
    await _pump(t, [_section('Daniel', _history(2))]);
    await _pump(t, [_section('Daniel', _history(10))]);
    expect(find.textContaining('dev'), findsNWidgets(3));
    expect(_more(8), findsOneWidget);
  });
}
