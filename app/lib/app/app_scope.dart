import 'package:flutter/widgets.dart';

import 'app_controller.dart';
import 'folder_picker.dart';
import 'folders.dart';

/// Gives the widget tree the [AppController] and refreshes it when the app
/// comes back to the foreground (the only lifecycle state it reacts to).
class AppScope extends StatefulWidget {
  const AppScope({
    required this.controller,
    required this.child,
    this.folders,
    this.picker,
    super.key,
  });

  final AppController controller;

  /// Pending saves and Apply (Android); null when the platform has none.
  final FoldersController? folders;

  /// How the user picks folders; null in tests that do not need it.
  final FolderPicker? picker;
  final Widget child;

  /// The controller, rebuilding the caller when the state changes.
  static AppController of(BuildContext context) {
    final scope = context
        .dependOnInheritedWidgetOfExactType<_AppScopeInherited>();
    assert(scope != null, 'No AppScope above this context');
    return scope!.notifier!;
  }

  /// The controller if there is an [AppScope] above, else null, without
  /// subscribing the caller to state changes. For callbacks (shortcuts,
  /// buttons): reading with [of] there would make the caller rebuild on every
  /// later change.
  static AppController? maybeRead(BuildContext context) =>
      context.getInheritedWidgetOfExactType<_AppScopeInherited>()?.notifier;

  /// The folders controller, or null (desktop, tests). Not subscribed: listen
  /// to it with a `ListenableBuilder`.
  static FoldersController? foldersOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<_FoldersInherited>()?.folders;

  /// The folder picker, or null when none was given.
  static FolderPicker? pickerOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<_FoldersInherited>()?.picker;

  @override
  State<AppScope> createState() => _AppScopeState();
}

class _AppScopeState extends State<AppScope> with WidgetsBindingObserver {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    widget.controller.addListener(_stamp);
    _stamp();
    widget.folders?.refresh();
  }

  void _stamp() =>
      widget.folders?.onSyncStamp(widget.controller.state.status?.lastSyncMs);

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    widget.controller.removeListener(_stamp);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      widget.controller.refresh();
      widget.folders?.refresh();
    }
  }

  @override
  Widget build(BuildContext context) => _AppScopeInherited(
    notifier: widget.controller,
    child: _FoldersInherited(
      folders: widget.folders,
      picker: widget.picker,
      child: widget.child,
    ),
  );
}

class _FoldersInherited extends InheritedWidget {
  const _FoldersInherited({
    required this.folders,
    required this.picker,
    required super.child,
  });

  final FoldersController? folders;
  final FolderPicker? picker;

  @override
  bool updateShouldNotify(_FoldersInherited old) =>
      folders != old.folders || picker != old.picker;
}

class _AppScopeInherited extends InheritedNotifier<AppController> {
  const _AppScopeInherited({required super.notifier, required super.child});
}
