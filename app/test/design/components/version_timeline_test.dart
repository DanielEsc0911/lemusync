import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/design/components/version_timeline.dart';

import '../../screens/harness.dart';
import '../../support/fake_link.dart';

List<TimelineVersion> _vs(int n, {int head = 0}) => [
  for (var i = 0; i < n; i++)
    TimelineVersion(
      id: 'v$i',
      device: 'dev$i',
      when: '${i + 1} h ago',
      size: '1 MB',
      current: i == head,
    ),
];

Future<void> _pump(WidgetTester t, Widget w) async {
  t.view.physicalSize = const Size(390, 3000);
  t.view.devicePixelRatio = 1;
  addTearDown(t.view.reset);
  final c = AppController(FakeDaemonLink());
  addTearDown(c.dispose);
  await t.pumpWidget(harness(c, w, height: 3000));
  await t.pump();
}

void main() {
  testWidgets('no limit shows every row', (t) async {
    await _pump(t, VersionTimeline(versions: _vs(6), onRestore: (_) {}));
    expect(find.textContaining('dev'), findsNWidgets(6));
  });

  testWidgets('limit 2 shows 2 rows plus a clipped peek', (t) async {
    await _pump(
      t,
      VersionTimeline(versions: _vs(6), limit: 2, onRestore: (_) {}),
    );
    expect(find.textContaining('dev'), findsNWidgets(3));
    final full = t.getSize(find.byKey(const ValueKey("timeline-row-0"))).height;
    final peek = t.getSize(find.byKey(const ValueKey('timeline-peek'))).height;
    expect(peek, lessThan(full * 0.7));
    expect(peek, greaterThan(full * 0.3));
  });

  testWidgets('the head is never hidden by the limit', (t) async {
    await _pump(
      t,
      VersionTimeline(versions: _vs(10, head: 6), limit: 2, onRestore: (_) {}),
    );
    expect(find.text('dev0'), findsOneWidget);
    expect(find.text('dev6'), findsOneWidget);
    expect(find.text('dev1'), findsOneWidget);
    expect(find.text('dev2'), findsNothing);
  });

  testWidgets('the peek ignores pointers', (t) async {
    await _pump(
      t,
      VersionTimeline(versions: _vs(5), limit: 2, onRestore: (_) {}),
    );
    final peek = find.byKey(const ValueKey('timeline-peek'));
    expect(
      find.descendant(of: peek, matching: find.byType(IgnorePointer)),
      findsWidgets,
    );
    expect(
      find.descendant(of: peek, matching: find.byType(ExcludeSemantics)),
      findsWidgets,
    );
  });

  testWidgets('tabbing a collapsed timeline never focuses the peek', (t) async {
    await _pump(
      t,
      VersionTimeline(versions: _vs(6), limit: 2, onRestore: (_) {}),
    );
    final peek = find.byKey(const ValueKey('timeline-peek'));
    for (var i = 0; i < 6; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      final f = FocusManager.instance.primaryFocus;
      if (f?.context != null) {
        expect(
          find.descendant(
            of: peek,
            matching: find.byElementPredicate((e) => e == f!.context),
          ),
          findsNothing,
        );
        expect(
          f!.context!.findAncestorWidgetOfExactType<ExcludeFocus>(),
          isNull,
        );
      }
    }
  });

  testWidgets('two current versions: no crash, first is the head', (t) async {
    final vs = [
      for (var i = 0; i < 5; i++)
        TimelineVersion(
          id: 'v$i',
          device: 'dev$i',
          when: 'w',
          size: 's',
          current: i == 0 || i == 3,
        ),
    ];
    await _pump(t, VersionTimeline(versions: vs, limit: 2, onRestore: (_) {}));
    expect(find.text('dev0'), findsOneWidget);
    expect(find.text('dev1'), findsOneWidget);
    expect(find.text('dev3'), findsNothing);
  });
}
