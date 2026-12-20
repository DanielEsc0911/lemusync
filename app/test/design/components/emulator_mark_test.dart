import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/emulator_mark.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/icons.dart';
import 'package:lemusync/design/licenses.dart';

Widget _wrap(Widget child) =>
    Directionality(textDirection: TextDirection.ltr, child: child);

void main() {
  testWidgets('a known emulator shows its bundled icon', (tester) async {
    await tester.pumpWidget(
      _wrap(const EmulatorMark(emulator: 'cemu', size: 16)),
    );
    final image = tester.widget<Image>(find.byType(Image));
    final provider = image.image as ResizeImage;
    expect(
      (provider.imageProvider as AssetImage).assetName,
      'assets/emulators/cemu.png',
    );
    expect(find.byIcon(LsIcons.gamepad), findsNothing);
  });

  testWidgets('an unknown emulator shows the gamepad icon', (tester) async {
    await tester.pumpWidget(
      _wrap(const EmulatorMark(emulator: 'nope', size: 16)),
    );
    expect(find.byType(Image), findsNothing);
    expect(find.byIcon(LsIcons.gamepad), findsOneWidget);
  });

  testWidgets('the mark is excluded from semantics', (tester) async {
    await tester.pumpWidget(
      _wrap(const EmulatorMark(emulator: 'dolphin', size: 16)),
    );
    expect(
      find.descendant(
        of: find.byType(EmulatorMark),
        matching: find.byType(ExcludeSemantics),
      ),
      findsWidgets,
    );
  });

  test('the license registry lists Dolphin and Cemu', () {
    expect(brandLicenseNames, containsAll(['Dolphin', 'Cemu']));
  });

  test('the card keeps its emulator id optional', () {
    const card = GameCard(title: 't', emulator: 'Cemu', emulatorId: 'cemu');
    expect(card.emulatorId, 'cemu');
  });
}
