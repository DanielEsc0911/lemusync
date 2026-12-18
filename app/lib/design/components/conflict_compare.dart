import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../tokens/colors.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';
import 'ls_surface.dart';

/// One head of a conflict; every text is preformatted by the caller.
class CompareHead {
  const CompareHead({
    required this.id,
    required this.device,
    required this.when,
    required this.size,
    required this.files,
  });

  final String id;
  final String device;
  final String when;
  final String size;
  final int files;
}

/// The heads of a conflicted save, one column each: side by side only for
/// exactly two heads from [LsSize.breakpointMedium], stacked otherwise. Order
/// follows [heads]. [footer], if given, sits below the heads at full width.
class ConflictCompare extends StatelessWidget {
  const ConflictCompare({
    super.key,
    required this.heads,
    required this.onChoose,
    this.footer,
  });

  final List<CompareHead> heads;
  final ValueChanged<CompareHead> onChoose;
  final Widget? footer;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final cards = [
        for (final h in heads) _HeadCard(head: h, onChoose: onChoose),
      ];
      final sideBySide =
          heads.length == 2 && box.maxWidth >= LsSize.breakpointMedium;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: LsSpace.md,
        children: [
          if (sideBySide)
            IntrinsicHeight(
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: LsSpace.md,
                children: [for (final card in cards) Expanded(child: card)],
              ),
            )
          else
            ...cards,
          ?footer,
        ],
      );
    },
  );
}

class _HeadCard extends StatelessWidget {
  const _HeadCard({required this.head, required this.onChoose});

  final CompareHead head;
  final ValueChanged<CompareHead> onChoose;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final l = AppLocalizations.of(context);
    final files = l.compareFiles(head.files);
    final label = [head.device, head.when, head.size, files].join(', ');
    return LsSurface(
      level: LsSurfaceLevel.raised,
      padding: const EdgeInsets.all(LsSpace.md),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: LsSpace.sm,
        children: [
          Semantics(
            container: true,
            label: label,
            child: ExcludeSemantics(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: LsSpace.xs,
                children: [
                  Text(
                    head.device,
                    style: LsType.title.copyWith(color: c.onSurface),
                  ),
                  for (final line in [head.when, head.size, files])
                    Text(
                      line,
                      style: LsType.body.copyWith(color: c.onSurfaceMuted),
                    ),
                ],
              ),
            ),
          ),
          Semantics(
            label: l.compareChooseFor(head.device),
            button: true,
            excludeSemantics: true,
            child: FilledButton(
              onPressed: () => onChoose(head),
              child: Text(l.compareChoose),
            ),
          ),
        ],
      ),
    );
  }
}
