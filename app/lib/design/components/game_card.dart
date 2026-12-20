import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../icons.dart';
import '../status.dart';
import '../tokens/colors.g.dart';
import '../tokens/shape.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';
import 'cartridge_border.dart';
import 'emulator_mark.dart';
import 'ls_surface.dart';
import 'status_badge.dart';

/// A game as a cartridge: grip notch on top, a sunken label with the title
/// and emulator, the status dot, an optional lease line and Play.
class GameCard extends StatelessWidget {
  const GameCard({
    super.key,
    required this.title,
    required this.emulator,
    this.emulatorId,
    this.status = LsStatus.synced,
    this.lastSynced,
    this.lease,
    this.note,
    this.reserveNote = false,
    this.selected = false,
    this.onPlay,
    this.onTap,
  });

  final String title;
  final String emulator;

  /// The profile id, for the emulator icon. Without it the gamepad shows.
  final String? emulatorId;
  final LsStatus status;

  /// Preformatted time, for example "2 min ago".
  final String? lastSynced;

  /// Preformatted lease text, for example "In use on Desktop".
  final String? lease;

  /// A muted line with a folder icon in the caption slot, for example "No game
  /// file on this device".
  final String? note;

  /// Reserve the [note] line even when there is none, so cards of one grid
  /// stay the same height when some of them have a note.
  final bool reserveNote;

  /// The game whose detail is open beside the grid: an accent edge and a check
  /// beside the status, and `selected` in semantics (not colour alone).
  final bool selected;
  final VoidCallback? onPlay;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final l = AppLocalizations.of(context);
    // Edge line (outline) outside, then the bevel gradient, then the fill.
    const edge = LsSize.bevel * 2;
    final outer = CartridgeBorder(
      side: BorderSide(color: selected ? c.accent : c.outline),
    );
    const inner = CartridgeBorder(
      radius: LsShape.radiusLg - edge,
      topRadius: LsShape.radiusSm - edge,
    );
    final label = [
      title,
      emulator,
      status.label(l),
      ?lease,
      ?note,
      if (lastSynced != null) l.gameLastSynced(lastSynced!),
    ].join(', ');

    final info = ExcludeSemantics(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: LsSpace.sm,
        children: [
          LsSurface(
            level: LsSurfaceLevel.sunken,
            radius: LsShape.radiusSm,
            padding: const EdgeInsets.all(LsSpace.md),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: LsSpace.xs,
              children: [
                // Two title lines are always reserved, so every card in a list
                // is as tall as the next one, whatever the title length.
                ConstrainedBox(
                  constraints: _minLines(context, LsType.title, 2),
                  child: Text(
                    title,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: LsType.title.copyWith(color: c.onSurface),
                  ),
                ),
                Row(
                  spacing: LsSpace.xs,
                  children: [
                    EmulatorMark(
                      emulator: emulatorId ?? '',
                      size: LsSize.iconSm,
                    ),
                    Expanded(
                      child: Text(
                        emulator,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          if (lease != null)
            Row(
              spacing: LsSpace.xs,
              children: [
                Icon(LsIcons.lock, size: LsSize.iconSm, color: c.attention),
                Expanded(
                  child: Text(
                    lease!,
                    style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                  ),
                ),
              ],
            ),
          // One caption line is reserved when there is no time to show.
          ConstrainedBox(
            constraints: lease == null && lastSynced == null
                ? _minLines(context, LsType.caption, 1)
                : const BoxConstraints(),
            child: lastSynced == null
                ? null
                : Text(
                    l.gameLastSynced(lastSynced!),
                    style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                  ),
          ),
          if (note != null || reserveNote)
            ConstrainedBox(
              constraints: _minLines(context, LsType.caption, 1),
              child: note == null
                  ? null
                  : Row(
                      key: const ValueKey('game-card-note'),
                      spacing: LsSpace.xs,
                      children: [
                        Icon(
                          LsIcons.folder,
                          size: LsSize.iconSm,
                          color: c.onSurfaceMuted,
                        ),
                        Expanded(
                          child: Text(
                            note!,
                            style: LsType.caption.copyWith(
                              color: c.onSurfaceMuted,
                            ),
                          ),
                        ),
                      ],
                    ),
            ),
        ],
      ),
    );

    return ClipPath(
      clipper: ShapeBorderClipper(shape: outer),
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: ShapeDecoration(shape: outer),
        child: DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(
              begin: Alignment.topLeft,
              end: Alignment.bottomRight,
              colors: [c.bevelLight, c.bevelDark],
            ),
          ),
          child: Padding(
            padding: const EdgeInsets.all(edge),
            child: ClipPath(
              clipper: const ShapeBorderClipper(shape: inner),
              child: ColoredBox(
                color: c.surfaceRaised,
                child: Material(
                  type: MaterialType.transparency,
                  child: Semantics(
                    container: true,
                    label: label,
                    button: onTap != null,
                    selected: selected,
                    child: InkWell(
                      onTap: onTap,
                      child: Padding(
                        // The label recess sits right under the notch.
                        padding: const EdgeInsets.fromLTRB(
                          LsSpace.md,
                          CartridgeBorder.notchDepth + LsSpace.xs,
                          LsSpace.md,
                          LsSpace.md,
                        ),
                        // When a grid stretches the card to its row, the grip
                        // stays at the bottom and the spare room is above it.
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          spacing: LsSpace.sm,
                          children: [
                            Column(
                              mainAxisSize: MainAxisSize.min,
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              spacing: LsSpace.sm,
                              children: [
                                info,
                                Row(
                                  children: [
                                    ExcludeSemantics(
                                      child: StatusBadge(
                                        status: status,
                                        compact: true,
                                      ),
                                    ),
                                    if (selected) ...[
                                      const SizedBox(width: LsSpace.sm),
                                      ExcludeSemantics(
                                        child: Icon(
                                          Icons.check_circle,
                                          size: LsSize.iconSm,
                                          color: c.accent,
                                        ),
                                      ),
                                    ],
                                    if (onPlay != null) ...[
                                      const Spacer(),
                                      IconButton.outlined(
                                        onPressed: onPlay,
                                        tooltip: l.gamePlay,
                                        icon: const Icon(
                                          LsIcons.play,
                                          size: LsSize.iconMd,
                                        ),
                                        color: c.accent,
                                        style: IconButton.styleFrom(
                                          side: BorderSide(color: c.outline),
                                        ),
                                      ),
                                    ],
                                  ],
                                ),
                              ],
                            ),
                            const _GripRidges(),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Height of [n] lines of [style] at the user's text scale.
double _lines(BuildContext context, TextStyle style, int n) =>
    MediaQuery.textScalerOf(context).scale(style.fontSize!) * style.height! * n;

BoxConstraints _minLines(BuildContext context, TextStyle style, int n) =>
    BoxConstraints(minHeight: _lines(context, style, n));

/// Three moulded ridges at the bottom centre, like the grip of a cartridge.
class _GripRidges extends StatelessWidget {
  const _GripRidges();

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return ExcludeSemantics(
      child: Align(
        child: FractionallySizedBox(
          widthFactor: 0.3,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: LsSpace.xs,
            children: [
              for (var i = 0; i < 3; i++)
                Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    SizedBox(
                      height: LsSize.bevel,
                      width: double.infinity,
                      child: ColoredBox(color: c.bevelDark),
                    ),
                    SizedBox(
                      height: LsSize.bevel,
                      width: double.infinity,
                      child: ColoredBox(color: c.bevelLight),
                    ),
                  ],
                ),
            ],
          ),
        ),
      ),
    );
  }
}
