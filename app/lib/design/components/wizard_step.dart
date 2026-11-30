import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../tokens/colors.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';

/// A button of a [WizardStep]: its label and what it does (null disables it).
class WizardAction {
  const WizardAction({required this.label, this.onPressed});

  final String label;
  final VoidCallback? onPressed;
}

/// One step of the setup or join flow, the same in every size class: a
/// "Step n of m" caption, the title, the [body] (a form, a list or text) and
/// the actions. [secondary] is Back (absent on the first step); [primary] is
/// Next or the step's own verb. Focus runs body, then Back, then primary.
///
/// Back keeps what the user typed, except secrets: the owner of the step
/// holds the values and must not keep a secret past its call.
class WizardStep extends StatelessWidget {
  const WizardStep({
    super.key,
    required this.title,
    required this.body,
    required this.primary,
    this.secondary,
    required this.step,
    required this.of,
  }) : assert(step >= 1 && step <= of, 'step must be within 1..of');

  final String title;
  final Widget body;
  final WizardAction primary;
  final WizardAction? secondary;

  /// 1-based position of this step, and how many steps the flow has.
  final int step;
  final int of;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final back = secondary;
    return Padding(
      padding: const EdgeInsets.all(LsSpace.xl),
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            Text(
              AppLocalizations.of(context).wizardStepOf(step, of),
              style: LsType.caption.copyWith(color: c.onSurfaceMuted),
            ),
            Semantics(
              header: true,
              child: Text(
                title,
                style: LsType.headline.copyWith(color: c.onSurface),
              ),
            ),
            body,
            Align(
              alignment: AlignmentDirectional.centerEnd,
              child: Wrap(
                alignment: WrapAlignment.end,
                spacing: LsSpace.sm,
                runSpacing: LsSpace.sm,
                children: [
                  if (back != null)
                    TextButton(
                      onPressed: back.onPressed,
                      child: Text(back.label),
                    ),
                  FilledButton(
                    onPressed: primary.onPressed,
                    child: Text(primary.label),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
