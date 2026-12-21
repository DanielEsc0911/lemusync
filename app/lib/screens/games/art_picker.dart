import 'dart:io';
import 'dart:math' as math;

import 'package:file_selector/file_selector.dart' as fs;
import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/call_result.dart';
import '../../bridge/link/art_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/ls_banner.dart';
import '../../design/components/progress_ring.dart';
import '../../design/icons.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/shape.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../settings/settings_section.dart';

/// Opens a file chooser for an image and returns its path, or null when
/// cancelled. Injected so tests never open a system dialog.
typedef ArtFileChooser = Future<String?> Function();

Future<String?> _systemChooser() async {
  final file = await fs.openFile(
    acceptedTypeGroups: const [
      fs.XTypeGroup(
        label: 'PNG, JPEG, WebP',
        extensions: ['png', 'jpg', 'jpeg', 'webp'],
        mimeTypes: ['image/png', 'image/jpeg', 'image/webp'],
      ),
    ],
  );
  return file?.path;
}

/// Shows the image picker for one game: a dialog on wide screens, a bottom
/// sheet on narrow ones (the breakpoint of the play sheet). True when the
/// chosen image changed.
Future<bool> showArtPicker(
  BuildContext context, {
  required String emulator,
  required String gameKey,
  ArtFileChooser? chooser,
  bool banner = false,
}) async {
  Widget body() => ArtPicker(
    emulator: emulator,
    gameKey: gameKey,
    chooser: chooser ?? _systemChooser,
    banner: banner,
  );
  final wide = MediaQuery.sizeOf(context).width >= LsSize.breakpointMedium;
  bool? result;
  if (wide) {
    result = await showDialog<bool>(
      context: context,
      builder: (_) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
          child: body(),
        ),
      ),
    );
  } else {
    result = await showModalBottomSheet<bool>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
      builder: (_) => body(),
    );
  }
  return result ?? false;
}

/// The picker's content. It closes itself after a successful change, popping true;
/// Esc and Cancel close it without one.
class ArtPicker extends StatefulWidget {
  const ArtPicker({
    super.key,
    required this.emulator,
    required this.gameKey,
    required this.chooser,
    this.banner = false,
  });

  final String emulator;
  final String gameKey;
  final ArtFileChooser chooser;

  /// Picks the page banner instead of the card image; adds **No banner**.
  final bool banner;

  @override
  State<ArtPicker> createState() => _ArtPickerState();
}

class _ArtPickerState extends State<ArtPicker> {
  bool _loading = true;
  bool _busy = false;
  ArtListingDto? _listing;
  String? _error;
  bool _started = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_started) return;
    _started = true;
    _load();
  }

  String _text(AppLocalizations l, dto.ConnectionState s) => switch (s) {
    dto.ConnectionState_Failed(code: 'art_too_large') => l.artErrorTooLarge,
    dto.ConnectionState_Failed(code: 'art_bad_image') => l.artErrorBadImage,
    dto.ConnectionState_Failed(code: 'art_not_found') => l.artErrorNotFound,
    dto.ConnectionState_Failed(code: 'art_network') => l.artErrorNetwork,
    dto.ConnectionState_Failed(code: 'art_io') => l.artErrorIo,
    dto.ConnectionState_Failed(code: 'usage', :final message)
        when message.startsWith('config_unknown_key') =>
      l.artErrorOldDaemon,
    _ => l.artErrorOther,
  };

  Future<void> _load() async {
    final link = AppScope.of(context).link;
    final l = AppLocalizations.of(context);
    final fetched = await link.artFetch(
      emulator: widget.emulator,
      key: widget.gameKey,
      all: true,
    );
    final listing = await link.artListing(
      widget.emulator,
      widget.gameKey,
      banner: widget.banner,
    );
    if (!mounted) return;
    setState(() {
      _loading = false;
      if (listing is CallOk<ArtListingDto>) _listing = listing.value;
      // Downloads being off is shown as a note, not as an error.
      final failure = listing is CallFailed<ArtListingDto>
          ? listing.state
          : fetched is CallFailed<ArtFetchDto>
          ? fetched.state
          : null;
      final off =
          failure is dto.ConnectionState_Failed &&
          failure.code == 'art_download_off';
      if (failure != null && !off) _error = _text(l, failure);
    });
  }

  /// Runs [call]; closes with a change on success, shows the error otherwise.
  Future<void> _change(Future<CallResult<void>> Function() call) async {
    if (_busy) return;
    final l = AppLocalizations.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await call();
    if (!mounted) return;
    if (r is CallFailed<void>) {
      setState(() {
        _busy = false;
        _error = _text(l, r.state);
      });
      return;
    }
    Navigator.of(context).pop(true);
  }

  Future<void> _upload() async {
    final link = AppScope.of(context).link;
    final path = await widget.chooser();
    if (path == null || !mounted) return;
    await _change(
      () => link.artImport(
        widget.emulator,
        widget.gameKey,
        path,
        banner: widget.banner,
      ),
    );
  }

  void _openSettings() {
    final nav = Navigator.of(context, rootNavigator: true);
    final l = AppLocalizations.of(context);
    Navigator.of(context).pop();
    nav.push(
      MaterialPageRoute<void>(
        builder: (_) => Scaffold(
          appBar: AppBar(title: Text(SettingsSection.advanced.label(l))),
          body: SafeArea(child: settingsPage(SettingsSection.advanced)),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final link = AppScope.of(context).link;
    final listing = _listing;
    final items = listing?.items ?? const <ArtItemDto>[];
    return FocusTraversalGroup(
      policy: OrderedTraversalPolicy(),
      child: Padding(
        padding: const EdgeInsets.all(LsSpace.lg),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            Semantics(
              header: true,
              child: Text(
                widget.banner ? l.artBannerTitle : l.artPickerTitle,
                style: LsType.headline.copyWith(color: c.onSurface),
              ),
            ),
            Flexible(
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  spacing: LsSpace.md,
                  children: [
                    if (_error != null)
                      LsBanner(tone: LsStatus.error, message: _error!),
                    if (listing != null && listing.download != true)
                      LsBanner(
                        tone: LsStatus.attention,
                        message: l.artDownloadOff,
                        actionLabel: l.artOpenSettings,
                        onAction: _openSettings,
                      ),
                    if (_loading)
                      Semantics(
                        liveRegion: true,
                        label: l.artPickerLoading,
                        child: Row(
                          spacing: LsSpace.sm,
                          children: [
                            const ProgressRing(),
                            Flexible(
                              child: Text(
                                l.artPickerLoading,
                                style: LsType.body.copyWith(color: c.onSurface),
                              ),
                            ),
                          ],
                        ),
                      )
                    else if (items.isEmpty)
                      Text(
                        l.artPickerEmpty,
                        style: LsType.body.copyWith(color: c.onSurfaceMuted),
                      )
                    else
                      LayoutBuilder(
                        builder: (context, box) {
                          final cols = math.max(
                            2,
                            box.maxWidth ~/ (LsSize.target * 4),
                          );
                          final w =
                              (box.maxWidth - (cols - 1) * LsSpace.sm) / cols;
                          return Wrap(
                            spacing: LsSpace.sm,
                            runSpacing: LsSpace.sm,
                            children: [
                              for (final item in items)
                                SizedBox(
                                  width: w,
                                  child: _Candidate(
                                    item: item,
                                    selected: item.id == listing?.selected,
                                    onTap: _busy
                                        ? null
                                        : () => _change(
                                            () => link.artChoose(
                                              widget.emulator,
                                              widget.gameKey,
                                              item.id,
                                              banner: widget.banner,
                                            ),
                                          ),
                                  ),
                                ),
                            ],
                          );
                        },
                      ),
                    Wrap(
                      spacing: LsSpace.sm,
                      runSpacing: LsSpace.xs,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        OutlinedButton.icon(
                          onPressed: _busy ? null : _upload,
                          icon: const Icon(LsIcons.upload),
                          label: Text(l.artUpload),
                        ),
                        OutlinedButton(
                          onPressed: _busy
                              ? null
                              : () => _change(
                                  () => link.artChoose(
                                    widget.emulator,
                                    widget.gameKey,
                                    null,
                                    banner: widget.banner,
                                  ),
                                ),
                          child: Text(
                            widget.banner ? l.artSameAsCard : l.artUseAutomatic,
                          ),
                        ),
                        if (widget.banner)
                          OutlinedButton(
                            onPressed: _busy
                                ? null
                                : () => _change(
                                    () => link.artChoose(
                                      widget.emulator,
                                      widget.gameKey,
                                      'none',
                                      banner: true,
                                    ),
                                  ),
                            child: Text(l.artNoBanner),
                          ),
                      ],
                    ),
                    Text(
                      l.artUploadHint,
                      style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                    ),
                  ],
                ),
              ),
            ),
            Align(
              alignment: Alignment.centerRight,
              child: TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: Text(l.confirmCancel),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _Candidate extends StatelessWidget {
  const _Candidate({
    required this.item,
    required this.selected,
    required this.onTap,
  });

  final ArtItemDto item;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final horizontal = item.orientation == ArtOrientationDto.horizontal;
    final orientation = horizontal ? l.artHorizontal : l.artVertical;
    final size = l.artSize('${item.width}', '${item.height}');
    final label = selected
        ? l.artCandidateSelectedLabel(orientation, size)
        : l.artCandidateLabel(orientation, size);
    final dpr = MediaQuery.devicePixelRatioOf(context);
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      excludeSemantics: true,
      onTap: onTap,
      child: InkWell(
        key: ValueKey('art-${item.id}'),
        onTap: onTap,
        borderRadius: BorderRadius.circular(LsShape.radiusMd),
        child: Container(
          constraints: const BoxConstraints(minHeight: LsSize.target),
          padding: const EdgeInsets.all(LsSpace.xs),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(LsShape.radiusMd),
            border: Border.all(
              color: selected ? c.accent : c.outline,
              width: selected ? LsSize.focusRing : LsSize.bevel,
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: LsSpace.xs,
            children: [
              AspectRatio(
                aspectRatio: 2,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(LsShape.radiusSm),
                  child: ColoredBox(
                    color: c.surfaceSunken,
                    child: LayoutBuilder(
                      builder: (context, box) => Image.file(
                        File(item.path),
                        cacheWidth: (box.maxWidth * dpr).ceil(),
                        fit: horizontal ? BoxFit.cover : BoxFit.contain,
                        gaplessPlayback: true,
                        errorBuilder: (_, _, _) => const SizedBox.shrink(),
                      ),
                    ),
                  ),
                ),
              ),
              Row(
                spacing: LsSpace.xs,
                children: [
                  Expanded(
                    child: Text(
                      item.id == 'custom'
                          ? '${l.artCustom} · $orientation'
                          : orientation,
                      style: LsType.label.copyWith(color: c.onSurface),
                    ),
                  ),
                  if (selected)
                    Icon(LsIcons.check, size: LsSize.iconSm, color: c.accent),
                ],
              ),
              Text(
                size,
                style: LsType.caption.copyWith(color: c.onSurfaceMuted),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
