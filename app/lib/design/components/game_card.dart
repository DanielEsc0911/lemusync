import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../icons.dart';
import '../status.dart';
import '../tokens/colors.g.dart';
import '../tokens/motion.g.dart';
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
    this.gameKey,
    this.art,
    this.status = LsStatus.synced,
    this.lastSynced,
    this.lease,
    this.note,
    this.reserveNote = false,
    this.selected = false,
    this.onPlay,
    this.onTap,
    this.focusNode,
  });

  final String title;
  final String emulator;

  /// The profile id, for the emulator icon. Without it the gamepad shows.
  final String? emulatorId;

  /// The game key, for the tint of the no-art recess (D76). Falls back to the
  /// title when the caller has none.
  final String? gameKey;

  /// A file in the app's art cache for the 2:1 image area; without it, or
  /// when it can't be read, the title shows on a tint. The area is always
  /// reserved, so cards keep one height.
  final String? art;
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

  /// Focus node of the primary tap target, so a screen can focus this card.
  final FocusNode? focusNode;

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
                // The image and the two reserved title lines below it. With
                // no art (or a failed load) one tinted block fills both, so
                // cards with and without art are equally tall.
                _CardArt(
                  path: art,
                  emulatorId: emulatorId ?? '',
                  title: title,
                  tint: artTint(
                    c,
                    artTintIndex(emulatorId ?? emulator, gameKey ?? title),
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
                      focusNode: focusNode,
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

/// The 2:1 image area: horizontal art cropped to fill, vertical art whole on
/// the sunken surface, the emulator mark when there is none or it fails.
class _CardArt extends StatefulWidget {
  const _CardArt({
    required this.path,
    required this.emulatorId,
    required this.title,
    required this.tint,
  });

  final String? path;
  final String emulatorId;
  final String title;
  final Color tint;

  @override
  State<_CardArt> createState() => _CardArtState();
}

/// Decode width step, in physical pixels.
const _step = 128;

class _CardArtState extends State<_CardArt> {
  ImageStream? _stream;
  ImageStreamListener? _listener;

  /// The path whose shape is known, and whether it is horizontal. Fit uses
  /// cover only when this matches the path on screen.
  String? _shapePath;
  bool _horizontal = false;
  bool _resolving = false;
  bool _failed = false;

  @override
  void initState() {
    super.initState();
    _detect();
  }

  @override
  void didUpdateWidget(_CardArt old) {
    super.didUpdateWidget(old);
    if (old.path != widget.path) {
      _failed = false;
      _detect();
    }
  }

  /// Reads the shape from a small decode, outside layout. A cached image
  /// answers synchronously, so then no setState is needed.
  void _detect() {
    _unlisten();
    final path = widget.path;
    if (path == null) return;
    final listener = ImageStreamListener(
      (info, _) {
        _shapePath = path;
        _horizontal = info.image.width >= info.image.height;
        if (!_resolving && mounted) setState(() {});
      },
      onError: (_, _) {
        if (_resolving) {
          _failed = true;
        } else if (mounted) {
          setState(() => _failed = true);
        }
      },
    );
    _listener = listener;
    _resolving = true;
    _stream = ResizeImage(
      FileImage(File(path)),
      width: _step,
    ).resolve(ImageConfiguration.empty)..addListener(listener);
    _resolving = false;
  }

  void _unlisten() {
    final listener = _listener;
    if (listener != null) _stream?.removeListener(listener);
    _stream = null;
    _listener = null;
  }

  @override
  void dispose() {
    _unlisten();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final path = widget.path;
    // No art, or it failed to load: one tint over the image and title slots.
    final tile = KeyedSubtree(
      key: const ValueKey('game-card-art'),
      child: ExcludeSemantics(
        child: ClipRRect(
          borderRadius: BorderRadius.circular(LsShape.radiusSm),
          child: ColoredBox(
            color: widget.tint,
            child: _TitleRecess(
              title: widget.title,
              emulatorId: widget.emulatorId,
              textColor: c.onArtTint,
              minTitleSlot: _lines(context, LsType.title, 2) + LsSpace.xs,
            ),
          ),
        ),
      ),
    );
    if (path == null || _failed) return tile;
    final image = LayoutBuilder(
      builder: (context, box) {
        final dpr = MediaQuery.devicePixelRatioOf(context);
        // Whole steps, so a window drag reuses cache entries.
        final px = ((box.maxWidth * dpr) / _step).ceil() * _step;
        final provider = ResizeImage(FileImage(File(path)), width: px);
        final cover = _shapePath == path && _horizontal;
        final reduce = MediaQuery.disableAnimationsOf(context);
        return Image(
          image: provider,
          fit: cover ? BoxFit.cover : BoxFit.contain,
          gaplessPlayback: true,
          filterQuality: FilterQuality.medium,
          frameBuilder: (context, child, frame, sync) {
            if (reduce || sync) return child;
            return AnimatedOpacity(
              opacity: frame == null ? 0 : 1,
              duration: LsMotion.medium,
              curve: LsMotion.standard,
              child: child,
            );
          },
          errorBuilder: (_, _, _) {
            WidgetsBinding.instance.addPostFrameCallback((_) {
              if (mounted && !_failed) setState(() => _failed = true);
            });
            return ColoredBox(color: widget.tint);
          },
        );
      },
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: LsSpace.xs,
      children: [
        KeyedSubtree(
          key: const ValueKey('game-card-art'),
          child: ExcludeSemantics(
            child: AspectRatio(
              aspectRatio: 2,
              child: ClipRRect(
                borderRadius: BorderRadius.circular(LsShape.radiusSm),
                child: ColoredBox(color: c.surfaceSunken, child: image),
              ),
            ),
          ),
        ),
        // Two title lines are always reserved, so every card in a list is as
        // tall as the next one, whatever the title length.
        ConstrainedBox(
          constraints: _minLines(context, LsType.title, 2),
          child: Text(
            widget.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: LsType.title.copyWith(color: c.onSurface),
          ),
        ),
      ],
    );
  }
}

/// FNV-1a 32-bit over the UTF-8 bytes of `'$emulator/$key'.toLowerCase()`,
/// modulo 6: the tint a game keeps (D76).
int artTintIndex(String emulator, String key) {
  var hash = 0x811C9DC5;
  for (final byte in utf8.encode('$emulator/$key'.toLowerCase())) {
    hash = ((hash ^ byte) * 0x01000193) & 0xFFFFFFFF;
  }
  return hash % 6;
}

/// The tint role at [index] (0 to 5).
Color artTint(LsColors c, int index) => [
  c.artTint1,
  c.artTint2,
  c.artTint3,
  c.artTint4,
  c.artTint5,
  c.artTint6,
][index];

/// The no-art tile. It is at least as tall as the 2:1 image plus the two
/// reserved title lines (the sizer), and grows when the title needs more.
class _TitleRecess extends StatelessWidget {
  const _TitleRecess({
    required this.title,
    required this.emulatorId,
    required this.textColor,
    required this.minTitleSlot,
  });

  final String title;
  final String emulatorId;
  final Color textColor;
  final double minTitleSlot;

  @override
  Widget build(BuildContext context) {
    return Stack(
      alignment: Alignment.center,
      children: [
        // Invisible: only gives the tile its minimum height.
        Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const AspectRatio(aspectRatio: 2, child: SizedBox.shrink()),
            SizedBox(height: minTitleSlot),
          ],
        ),
        Padding(
          padding: const EdgeInsets.all(LsSpace.md),
          child: Text(
            title,
            maxLines: 3,
            textAlign: TextAlign.center,
            overflow: TextOverflow.ellipsis,
            style: LsType.title.copyWith(color: textColor),
          ),
        ),
        Positioned(
          right: LsSpace.xs,
          bottom: LsSpace.xs,
          child: EmulatorMark(emulator: emulatorId, size: LsSize.iconSm),
        ),
      ],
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
