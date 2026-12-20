import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../bridge/link/devices_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/device_chip.dart';
import '../../design/components/empty_state.dart';
import '../../design/components/error_state.dart';
import '../../design/components/ls_surface.dart';
import '../../design/icons.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../command_line.dart';
import '../connection_gate.dart';
import '../home/home_screen.dart' show Clock;
import '../home/status_mapper.dart' show relative;
import 'devices_controller.dart';

/// Devices: who uses this repo and who is playing now. Fetched on open, when
/// the connection comes back, after Retry and when `last_sync_ms` changes; no
/// polling. [onOpenSettings] is null while Settings is not built, and the
/// link to it is then hidden (F2: no dead link).
class DevicesScreen extends StatefulWidget {
  const DevicesScreen({
    super.key,
    this.clock = DateTime.now,
    this.onOpenSettings,
  });

  final Clock clock;
  final VoidCallback? onOpenSettings;

  @override
  State<DevicesScreen> createState() => _DevicesScreenState();
}

class _DevicesScreenState extends State<DevicesScreen> {
  DevicesController? _controller;
  BigInt? _stamp;
  bool _wasOnline = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final app = AppScope.of(context);
    final controller = _controller ??= DevicesController(app.link);
    final stamp = app.state.status?.lastSyncMs;
    final online = app.state.online;
    final stampChanged = stamp != _stamp;
    final cameOnline = online && !_wasOnline;
    _stamp = stamp;
    _wasOnline = online;
    if (online && (cameOnline || stampChanged)) controller.load();
  }

  @override
  void dispose() {
    _controller?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _controller!,
    builder: (context, _) => _body(context),
  );

  Widget _body(BuildContext context) {
    final l = AppLocalizations.of(context);
    final controller = _controller!;
    final games = AppScope.of(context).state.games;
    final devices = controller.devices;
    final Widget body;
    if (devices != null) {
      body = devices.isEmpty
          ? _Centered(
              children: [
                EmptyState(
                  title: l.devicesEmptyTitle,
                  body: l.devicesEmptyBody,
                ),
                const CommandLine(command: 'lemusync devices'),
              ],
            )
          : ListView.separated(
              key: const ValueKey('devices-list'),
              padding: const EdgeInsets.all(LsSpace.lg),
              itemCount: devices.length,
              separatorBuilder: (_, _) => const SizedBox(height: LsSpace.md),
              itemBuilder: (context, i) => Align(
                alignment: Alignment.topCenter,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    maxWidth: LsSize.breakpointMedium,
                  ),
                  child: _DeviceRow(
                    device: devices[i],
                    games: games,
                    now: widget.clock(),
                    onOpenSettings: widget.onOpenSettings,
                  ),
                ),
              ),
            );
    } else if (!controller.loading && controller.error != null) {
      body = _Centered(
        children: [
          ErrorState(
            title: l.devicesErrorTitle,
            body: l.devicesErrorBody(controller.error!),
            onRetry: () {
              if (!controller.loading) controller.load();
            },
          ),
          const CommandLine(command: 'lemusync devices'),
        ],
      );
    } else {
      final muted = Theme.of(context).extension<LsColors>()!.onSurfaceMuted;
      body = Center(
        child: Semantics(
          liveRegion: true,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: LsSpace.md,
            children: [
              if (controller.loading)
                ExcludeSemantics(
                  child: SizedBox.square(
                    dimension: LsSize.iconMd,
                    child: CircularProgressIndicator(
                      strokeWidth: LsSize.focusRing,
                      color: muted,
                    ),
                  ),
                ),
              Text(l.devicesLoading, style: LsType.body.copyWith(color: muted)),
            ],
          ),
        ),
      );
    }
    return ConnectionGate(child: body);
  }
}

class _Centered extends StatelessWidget {
  const _Centered({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(LsSpace.lg),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: LsSpace.md,
          children: children,
        ),
      ),
    ),
  );
}

class _DeviceRow extends StatelessWidget {
  const _DeviceRow({
    required this.device,
    required this.games,
    required this.now,
    required this.onOpenSettings,
  });

  final DeviceDto device;
  final List<dto.GameEntry> games;
  final DateTime now;
  final VoidCallback? onOpenSettings;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final seen = device.lastSeenMs == null
        ? l.devicesLastSeenUnknown
        : l.devicesLastSeen(relative(l, now, device.lastSeenMs!.toInt()));
    final sessions = [
      for (final s in device.sessions)
        l.devicesPlaying(
          gameName(games, s),
          s.player,
          relative(l, now, s.sinceMs.toInt()),
        ),
    ];
    const body = LsType.body;
    final lineHeight = MediaQuery.textScalerOf(context)
        .scale(body.fontSize! * (body.height ?? 1.2));
    final caption = LsType.caption.copyWith(color: c.onSurfaceMuted);
    final mark = device.thisDevice ? l.devicesThisDevice : null;
    final info = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: LsSpace.sm,
      children: [
        DeviceChip(name: device.name, mark: mark),
        Text(seen, style: caption),
        for (final s in sessions)
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: LsSpace.xs,
            children: [
              SizedBox(
                height: lineHeight,
                child: Center(
                  child: Icon(
                    LsIcons.play,
                    size: LsSize.iconSm,
                    color: c.syncing,
                  ),
                ),
              ),
              Expanded(
                child: Text(s, style: LsType.body.copyWith(color: c.onSurface)),
              ),
            ],
          ),
      ],
    );
    return SizedBox(
      width: double.infinity,
      child: LsSurface(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.sm,
          children: [
            Semantics(
              container: true,
              label: [device.name, ?mark, seen, ...sessions].join('. '),
              child: ExcludeSemantics(child: info),
            ),
            if (device.thisDevice && onOpenSettings != null)
              TextButton.icon(
                onPressed: onOpenSettings,
                icon: const Icon(LsIcons.settings, size: LsSize.iconSm),
                label: Text(l.devicesSettingsLink),
                style: TextButton.styleFrom(
                  padding: const EdgeInsets.symmetric(vertical: LsSpace.sm),
                  alignment: Alignment.centerLeft,
                ),
              ),
          ],
        ),
      ),
    );
  }
}
