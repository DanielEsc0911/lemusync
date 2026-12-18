import 'package:flutter/material.dart';

import '../../design/tokens/colors.g.dart';
import '../../design/tokens/type.g.dart';

/// Body text of a step.
class StepText extends StatelessWidget {
  const StepText(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Text(text, style: LsType.body.copyWith(color: c.onSurfaceMuted));
  }
}
