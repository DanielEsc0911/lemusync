import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/secret_field.dart';
import 'package:lemusync/design/components/wizard_step.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

import '../../support/fonts.dart';

Widget _app(Widget child, {double scale = 1, String locale = 'en'}) =>
    MaterialApp(
      theme: lsTheme(LsColors.light),
      locale: Locale(locale),
      localizationsDelegates: const [
        AppLocalizations.delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      supportedLocales: AppLocalizations.supportedLocales,
      home: MediaQuery(
        data: MediaQueryData(textScaler: TextScaler.linear(scale)),
        child: Scaffold(
          body: Align(
            alignment: Alignment.topLeft,
            child: SizedBox(width: 320, child: child),
          ),
        ),
      ),
    );

WizardStep _step({VoidCallback? back, Widget? body}) => WizardStep(
  title: 'Choose your storage',
  body: body ?? const Text('Where should your saves live?'),
  step: 2,
  of: 5,
  primary: WizardAction(label: 'Next', onPressed: () {}),
  secondary: back == null ? null : WizardAction(label: 'Back', onPressed: back),
);

void main() {
  setUpAll(loadBrandFonts);

  group('WizardStep', () {
    testWidgets('shows caption, header title, body and actions', (t) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(_app(_step(back: () {})));
      expect(find.text('Step 2 of 5'), findsOneWidget);
      expect(find.text('Where should your saves live?'), findsOneWidget);
      expect(
        t.getSemantics(find.text('Choose your storage')),
        matchesSemantics(label: 'Choose your storage', isHeader: true),
      );
      expect(find.widgetWithText(FilledButton, 'Next'), findsOneWidget);
      expect(find.widgetWithText(TextButton, 'Back'), findsOneWidget);
      h.dispose();
    });

    testWidgets('no secondary means no Back button', (t) async {
      await t.pumpWidget(_app(_step()));
      expect(find.text('Back'), findsNothing);
    });

    testWidgets('null onPressed disables the primary action', (t) async {
      await t.pumpWidget(
        _app(
          const WizardStep(
            title: 'T',
            body: SizedBox(),
            step: 1,
            of: 3,
            primary: WizardAction(label: 'Next'),
          ),
        ),
      );
      expect(
        t.widget<FilledButton>(find.byType(FilledButton)).onPressed,
        isNull,
      );
    });

    testWidgets('actions are 48 dp tall', (t) async {
      await t.pumpWidget(_app(_step(back: () {})));
      for (final f in [find.byType(FilledButton), find.byType(TextButton)]) {
        expect(t.getSize(f).height, greaterThanOrEqualTo(48));
      }
    });

    testWidgets('focus order: field, toggle, Back, Next', (t) async {
      await t.pumpWidget(
        _app(
          _step(
            back: () {},
            body: const SecretField(label: 'Passphrase'),
          ),
        ),
      );
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      expect(
        t.widget<EditableText>(find.byType(EditableText)).focusNode.hasFocus,
        isTrue,
      );
      final order = <String>[];
      for (var i = 0; i < 3; i++) {
        await t.sendKeyEvent(LogicalKeyboardKey.tab);
        await t.pump();
        final f = FocusManager.instance.primaryFocus!.context!;
        order.add(
          f.findAncestorWidgetOfExactType<TextButton>() != null
              ? 'back'
              : f.findAncestorWidgetOfExactType<FilledButton>() != null
              ? 'next'
              : 'toggle',
        );
      }
      expect(order, ['toggle', 'back', 'next']);
    });

    for (final es in [false, true]) {
      testWidgets('200 % text at 320 px (${es ? 'es' : 'en'})', (t) async {
        await t.pumpWidget(
          _app(
            WizardStep(
              title: es
                  ? 'Elige dónde guardar tus partidas'
                  : 'Choose where your saves are kept',
              body: const SecretField(label: 'Passphrase', newSecret: true),
              step: 2,
              of: 5,
              primary: WizardAction(
                label: es ? 'Continuar' : 'Next',
                onPressed: () {},
              ),
              secondary: WizardAction(
                label: es ? 'Atrás' : 'Back',
                onPressed: () {},
              ),
            ),
            scale: 2,
            locale: es ? 'es' : 'en',
          ),
        );
        expect(t.takeException(), isNull);
      });
    }
  });

  group('SecretField', () {
    testWidgets('is obscured, no autofill, no suggestions', (t) async {
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      final e = t.widget<EditableText>(find.byType(EditableText));
      expect(e.obscureText, isTrue);
      expect(e.enableSuggestions, isFalse);
      expect(e.autocorrect, isFalse);
      expect(e.autofillHints, anyOf(isNull, isEmpty));
      expect(e.enableIMEPersonalizedLearning, isFalse);
    });

    testWidgets('toggle shows and hides', (t) async {
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      bool obscured() =>
          t.widget<EditableText>(find.byType(EditableText)).obscureText;
      await t.tap(find.byTooltip('Show'));
      await t.pump();
      expect(obscured(), isFalse);
      await t.tap(find.byTooltip('Hide'));
      await t.pump();
      expect(obscured(), isTrue);
    });

    testWidgets('toggle is at least 48 dp', (t) async {
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      final s = t.getSize(find.byTooltip('Show'));
      expect(s.width, greaterThanOrEqualTo(48));
      expect(s.height, greaterThanOrEqualTo(48));
    });

    testWidgets('reports changes', (t) async {
      String? last;
      await t.pumpWidget(
        _app(SecretField(label: 'Passphrase', onChanged: (v) => last = v)),
      );
      await t.enterText(find.byType(TextField), 'hunter2');
      expect(last, 'hunter2');
    });

    testWidgets('strength hint: length only, new secrets only', (t) async {
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      await t.enterText(find.byType(TextField), 'abc');
      await t.pump();
      expect(find.textContaining('Too short'), findsNothing);

      await t.pumpWidget(
        _app(
          const SecretField(
            key: ValueKey('new'),
            label: 'Passphrase',
            newSecret: true,
          ),
        ),
      );
      expect(find.textContaining('Too short'), findsNothing);
      await t.enterText(find.byType(TextField), 'abcdefg');
      await t.pump();
      expect(find.textContaining('Too short'), findsOneWidget);
      await t.enterText(find.byType(TextField), 'abcdefgh');
      await t.pump();
      expect(find.textContaining('Okay'), findsOneWidget);
      await t.enterText(find.byType(TextField), 'abcdefghijkl');
      await t.pump();
      expect(find.textContaining('Good.'), findsOneWidget);
    });

    testWidgets('clears a given controller when it leaves the tree', (t) async {
      final c = TextEditingController();
      await t.pumpWidget(_app(SecretField(label: 'Passphrase', controller: c)));
      await t.enterText(find.byType(TextField), 'secret');
      expect(c.text, 'secret');
      await t.pumpWidget(const SizedBox());
      expect(c.text, isEmpty);
      c.dispose();
    });

    testWidgets('swapping the controller clears the old one', (t) async {
      final a = TextEditingController();
      final b = TextEditingController();
      await t.pumpWidget(_app(SecretField(label: 'P', controller: a)));
      await t.enterText(find.byType(TextField), 'secret');
      await t.pumpWidget(_app(SecretField(label: 'P', controller: b)));
      expect(a.text, isEmpty);
      await t.enterText(find.byType(TextField), 'other');
      expect(b.text, 'other');
      await t.pumpWidget(_app(const SecretField(label: 'P')));
      expect(b.text, isEmpty);
      a.dispose();
      b.dispose();
    });

    testWidgets('a controller disposed by the caller first is fine', (t) async {
      final c = TextEditingController();
      await t.pumpWidget(_app(SecretField(label: 'P', controller: c)));
      c.dispose();
      await t.pumpWidget(const SizedBox());
      expect(t.takeException(), isNull);
    });

    testWidgets('no semantics value leaks the secret while obscured', (
      t,
    ) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      await t.enterText(find.byType(TextField), 'secret123');
      await t.pump();
      void walk(SemanticsNode n) {
        expect(n.value, isNot(contains('secret123')));
        n.visitChildren((SemanticsNode c) {
          walk(c);
          return true;
        });
      }

      walk(
        t.binding.renderViews.first.owner!.semanticsOwner!.rootSemanticsNode!,
      );
      h.dispose();
    });

    testWidgets('the toggle exposes its toggled state', (t) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      final f = find.byWidgetPredicate(
        (w) => w is Semantics && w.properties.toggled != null,
      );
      expect(t.getSemantics(f).flagsCollection.isToggled, ui.Tristate.isFalse);
      await t.tap(find.byType(IconButton));
      await t.pump();
      expect(t.getSemantics(f).flagsCollection.isToggled, ui.Tristate.isTrue);
      h.dispose();
    });

    testWidgets('input hardening flags are set', (t) async {
      await t.pumpWidget(_app(const SecretField(label: 'P')));
      final f = t.widget<TextField>(find.byType(TextField));
      expect(f.smartDashesType, SmartDashesType.disabled);
      expect(f.smartQuotesType, SmartQuotesType.disabled);
      expect(f.autofillHints, isEmpty);
      expect(f.autocorrect, isFalse);
    });

    testWidgets('the hint and step caption are in Spanish', (t) async {
      await t.pumpWidget(
        _app(
          WizardStep(
            title: 'T',
            body: const SecretField(label: 'P', newSecret: true),
            step: 3,
            of: 5,
            primary: WizardAction(label: 'X', onPressed: () {}),
          ),
          locale: 'es',
        ),
      );
      expect(find.text('Paso 3 de 5'), findsOneWidget);
      await t.enterText(find.byType(TextField), 'abc');
      await t.pump();
      expect(
        find.text('Muy corta. Usa al menos 8 caracteres.'),
        findsOneWidget,
      );
      await t.enterText(find.byType(TextField), 'abcdefgh');
      await t.pump();
      expect(
        find.text('Aceptable. Con 12 o más es más segura.'),
        findsOneWidget,
      );
      await t.enterText(find.byType(TextField), 'abcdefghijkl');
      await t.pump();
      expect(find.text('Buena.'), findsOneWidget);
    });

    testWidgets('its own controller goes away cleanly', (t) async {
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      await t.enterText(find.byType(TextField), 'secret');
      await t.pumpWidget(const SizedBox());
      expect(t.takeException(), isNull);
    });

    testWidgets('semantics carry the label and obscured flag', (t) async {
      final h = t.ensureSemantics();
      await t.pumpWidget(_app(const SecretField(label: 'Passphrase')));
      final n = t.getSemantics(find.bySemanticsLabel(RegExp('Passphrase')));
      expect(n.label, contains('Passphrase'));
      expect(n.flagsCollection.isObscured, isTrue);
      expect(n.flagsCollection.isTextField, isTrue);
      h.dispose();
    });

    for (final es in [false, true]) {
      testWidgets('200 % text at 320 px (${es ? 'es' : 'en'})', (t) async {
        await t.pumpWidget(
          _app(
            const SecretField(label: 'Passphrase', newSecret: true),
            scale: 2,
            locale: es ? 'es' : 'en',
          ),
        );
        await t.enterText(find.byType(TextField), 'abcdefg');
        await t.pump();
        expect(t.takeException(), isNull);
      });
    }
  });
}
