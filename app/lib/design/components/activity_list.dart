import 'package:flutter/material.dart';

import '../status.dart';
import '../tokens/colors.g.dart';
import '../tokens/shape.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';

/// One timeline entry, already localized and formatted (no bridge types).
class ActivityRow {
  const ActivityRow({
    required this.status,
    required this.icon,
    required this.title,
    required this.when,
    this.subtitle,
  });

  /// Colors the icon; never the only signal (icon and title say it too).
  final LsStatus status;
  final IconData icon;
  final String title;

  /// Game and player, when the entry has them.
  final String? subtitle;

  /// Relative time such as "2 min ago".
  final String when;
}

/// The activity timeline: rows in the given order (newest first), built
/// lazily. Each row is one semantics node "title, subtitle, when".
class ActivityList extends StatelessWidget {
  const ActivityList({
    super.key,
    required this.rows,
    this.padding = const EdgeInsets.all(LsSpace.lg),
    this.semanticLabel,
  });

  final List<ActivityRow> rows;
  final EdgeInsetsGeometry padding;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) => Semantics(
    label: semanticLabel,
    container: semanticLabel != null,
    child: ListView.separated(
      padding: padding,
      itemCount: rows.length,
      separatorBuilder: (_, _) => const SizedBox(height: LsSpace.md),
      itemBuilder: (_, i) => _Row(row: rows[i]),
    ),
  );
}

class _Row extends StatefulWidget {
  const _Row({required this.row});

  final ActivityRow row;

  @override
  State<_Row> createState() => _RowState();
}

/// A row is a Tab stop (keyboard users scroll the list by moving through
/// it) and shows the focus ring when it has the focus.
class _RowState extends State<_Row> {
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final row = widget.row;
    final c = Theme.of(context).extension<LsColors>()!;
    final label = [row.title, ?row.subtitle, row.when].join(', ');
    return Focus(
      onFocusChange: (v) => setState(() => _focused = v),
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(LsShape.radiusSm),
          border: Border.all(
            width: LsSize.focusRing,
            color: _focused ? c.focus : Colors.transparent,
          ),
        ),
        child: Padding(
          padding: const EdgeInsets.all(LsSpace.xs),
          child: _content(row, c, label),
        ),
      ),
    );
  }

  Widget _content(ActivityRow row, LsColors c, String label) {
    return Semantics(
      container: true,
      label: label,
      excludeSemantics: true,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          Icon(row.icon, size: LsSize.iconMd, color: row.status.color(c)),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  row.title,
                  style: LsType.body.copyWith(color: c.onSurface),
                ),
                if (row.subtitle != null)
                  Text(
                    row.subtitle!,
                    style: LsType.body.copyWith(color: c.onSurfaceMuted),
                  ),
                Text(
                  row.when,
                  style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
