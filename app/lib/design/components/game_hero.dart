import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../tokens/colors.g.dart';
import '../tokens/motion.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';
import 'emulator_mark.dart';

/// The banner at the top of game detail (D75): the game's art, a `surface`
/// scrim that fades in under the text, then the title, emulator mark and the
/// [actions]. 21:9 from [LsSize.breakpointMedium] up, 16:9 below, at most
/// [maxHeight] tall (more only when large text needs the room). Horizontal art
/// is cropped to fill; vertical art is shown whole on `surfaceSunken`. No
/// blur. High-contrast themes show no image.
///
/// When the file can't be read, [onArtFailed] fires once so the page can fall
/// back to the layout without a banner.
class GameHero extends StatefulWidget {
  const GameHero({
    super.key,
    required this.art,
    required this.emulator,
    this.emulatorId,
    this.title,
    this.actions = const [],
    this.trailing,
    this.onArtFailed,
  });

  /// A file in the app's art cache.
  final String art;
  final String emulator;
  final String? emulatorId;

  /// The game's name, drawn as the page header. Null when an app bar has it.
  final String? title;

  /// Play and Change image, wrapped under the title.
  final List<Widget> actions;

  /// A control at the top right, for example Close.
  final Widget? trailing;
  final VoidCallback? onArtFailed;

  /// The tallest the banner image area grows.
  static const double maxHeight = 320;

  /// Height of the fade between the image and the opaque text area.
  static const double fadeHeight = 48;

  /// The scrim is fully opaque behind the text, so its contrast is that of
  /// `onSurface` on `surface` whatever the image is.
  static const double scrimAlphaBehindText = 1;

  /// Banner height for a banner of [width].
  static double heightFor(double width) {
    final ratio = width >= LsSize.breakpointMedium ? 21 / 9 : 16 / 9;
    final h = width / ratio;
    return h > maxHeight ? maxHeight : h;
  }

  @override
  State<GameHero> createState() => _GameHeroState();
}

/// Decode width step, in physical pixels (as `GameCard`).
const _step = 128;

bool _isHighContrast(LsColors c) =>
    c.surface == LsColors.lightHighContrast.surface ||
    c.surface == LsColors.darkHighContrast.surface;

class _GameHeroState extends State<GameHero> {
  ImageStream? _stream;
  ImageStreamListener? _listener;
  String? _shapePath;
  bool _horizontal = false;
  bool _resolving = false;
  bool _reported = false;

  @override
  void initState() {
    super.initState();
    _detect();
  }

  @override
  void didUpdateWidget(GameHero old) {
    super.didUpdateWidget(old);
    if (old.art != widget.art) {
      _reported = false;
      _detect();
    }
  }

  /// Reads the shape from a small decode, outside layout.
  void _detect() {
    _unlisten();
    final path = widget.art;
    final listener = ImageStreamListener(
      (info, _) {
        _shapePath = path;
        _horizontal = info.image.width >= info.image.height;
        if (!_resolving && mounted) setState(() {});
      },
      onError: (_, _) {
        if (_reported) return;
        _reported = true;
        SchedulerBinding.instance.addPostFrameCallback((_) {
          if (mounted) widget.onArtFailed?.call();
        });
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

  Widget _image(BuildContext context, LsColors c, double width) {
    final dpr = MediaQuery.devicePixelRatioOf(context);
    final px = ((width * dpr) / _step).ceil() * _step;
    final cover = _shapePath == widget.art && _horizontal;
    final reduce = MediaQuery.disableAnimationsOf(context);
    return ColoredBox(
      color: c.surfaceSunken,
      child: Image(
        key: const ValueKey('game-hero-image'),
        image: ResizeImage(FileImage(File(widget.art)), width: px),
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
        errorBuilder: (_, _, _) => const SizedBox.shrink(),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final plain = _isHighContrast(c);
    final text = ColoredBox(
      key: const ValueKey('game-hero-text'),
      color: c.surface.withValues(alpha: GameHero.scrimAlphaBehindText),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(
          LsSpace.lg,
          0,
          LsSpace.lg,
          LsSpace.md,
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.sm,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (widget.title != null)
                        Semantics(
                          header: true,
                          child: Text(
                            widget.title!,
                            style: LsType.headline.copyWith(color: c.onSurface),
                          ),
                        ),
                      Row(
                        spacing: LsSpace.xs,
                        children: [
                          EmulatorMark(
                            emulator: widget.emulatorId ?? widget.emulator,
                            size: LsSize.iconMd,
                          ),
                          Flexible(
                            child: Text(
                              widget.emulator,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: LsType.caption.copyWith(
                                color: c.onSurfaceMuted,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                ?widget.trailing,
              ],
            ),
            Wrap(
              spacing: LsSpace.sm,
              runSpacing: LsSpace.sm,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: widget.actions,
            ),
          ],
        ),
      ),
    );
    return LayoutBuilder(
      builder: (context, box) {
        final h = GameHero.heightFor(box.maxWidth);
        return Stack(
          children: [
            if (!plain)
              Positioned(
                top: 0,
                left: 0,
                right: 0,
                height: h,
                child: ExcludeSemantics(
                  child: _image(context, c, box.maxWidth),
                ),
              ),
            // A Stack loosens its children, so the minimum height is here.
            ConstrainedBox(
              constraints: BoxConstraints(minHeight: plain ? 0 : h),
              child: Column(
                mainAxisAlignment: MainAxisAlignment.end,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (!plain)
                    SizedBox(
                      height: GameHero.fadeHeight,
                      child: DecoratedBox(
                        key: const ValueKey('game-hero-fade'),
                        decoration: BoxDecoration(
                          gradient: LinearGradient(
                            begin: Alignment.topCenter,
                            end: Alignment.bottomCenter,
                            colors: [c.surface.withValues(alpha: 0), c.surface], // brand-literal-ok: transparent end of the surface scrim
                          ),
                        ),
                      ),
                    ),
                  text,
                ],
              ),
            ),
          ],
        );
      },
    );
  }
}
