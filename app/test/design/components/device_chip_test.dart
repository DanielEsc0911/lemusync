import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/device_chip.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';

import '../../support/fonts.dart';

void main() {
  setUpAll(loadBrandFonts);

  Future<void> pump(WidgetTester t, Widget chip, {double scale = 1}) async {
    t.view.physicalSize = const Size(320, 600);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: lsTheme(LsColors.light),
        home: MediaQuery(
          data: MediaQueryData(textScaler: TextScaler.linear(scale)),
          child: Material(child: Center(child: chip)),
        ),
      ),
    );
  }

  testWidgets('plain chip shows the name only', (t) async {
    await pump(t, const DeviceChip(name: 'Deck'));
    expect(find.text('Deck'), findsOneWidget);
    expect(find.text('This device'), findsNothing);
  });

  testWidgets('this device is marked in words', (t) async {
    final h = t.ensureSemantics();
    await pump(t, const DeviceChip(name: 'Desktop', mark: 'This device'));
    expect(find.text('This device'), findsOneWidget);
    expect(find.bySemanticsLabel('This device'), findsOneWidget);
    h.dispose();
  });

  testWidgets('a long name wraps at 200 % without overflow', (t) async {
    await pump(t, DeviceChip(name: 'N' * 60, mark: 'This device'), scale: 2);
    expect(t.takeException(), isNull);
  });
}
