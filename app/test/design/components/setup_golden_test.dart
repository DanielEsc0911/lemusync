@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/secret_field.dart';
import 'package:lemusync/design/components/wizard_step.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/design/tokens/space.g.dart';

import '../../support/fonts.dart';
import '../../support/golden.dart';

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('wizard_step', (t) async {
    await goldenMatrix(
      t,
      'wizard_step',
      () => WizardStep(
        title: 'Choose a passphrase',
        body: const Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            Text('It protects your saves before they leave this device.'),
            SecretField(label: 'Passphrase', newSecret: true),
          ],
        ),
        step: 3,
        of: 5,
        primary: WizardAction(label: 'Next', onPressed: () {}),
        secondary: WizardAction(label: 'Back', onPressed: () {}),
      ),
      sizes: const [Size(390, 500), Size(900, 500)],
      locales: const [Locale('en')],
    );
  }, skip: !Platform.isLinux);

  testWidgets('secret_field.hint', (t) async {
    await goldenMatrix(
      t,
      'secret_field.hint',
      () => const SizedBox(
        width: 340,
        height: 460,
        child: Padding(
          padding: EdgeInsets.only(top: LsSpace.lg),
          child: SecretField(label: 'Passphrase', newSecret: true),
        ),
      ),
      sizes: const [Size(390, 500)],
      locales: const [Locale('en')],
      themes: const {'light': LsColors.light},
      settle: (t) async {
        await t.enterText(find.byType(TextField), 'abcdefgh');
        await t.pumpAndSettle();
      },
    );
  }, skip: !Platform.isLinux);
}
