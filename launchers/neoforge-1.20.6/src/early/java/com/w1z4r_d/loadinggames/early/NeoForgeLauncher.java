package com.w1z4r_d.loadinggames.early;

import java.nio.file.Path;
import java.util.Arrays;
import java.util.ConcurrentModificationException;
import java.util.List;
import net.neoforged.fml.ModLoader;
import net.neoforged.fml.loading.FMLLoader;
import net.neoforged.fml.loading.FMLPaths;
import net.neoforged.fml.loading.progress.StartupNotificationManager;
import net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper;

/** Runs right before NeoForge creates its loading window. */
public final class NeoForgeLauncher extends EarlyWindowLauncher implements GraphicsBootstrapper {
    @Override
    public String name() {
        return "loadinggames";
    }

    @Override
    public void bootstrap(String[] arguments) {
        var target = Arrays.asList(arguments).indexOf("--launchTarget") + 1;
        if (target > 0 && target < arguments.length && opensWindow(arguments[target])) {
            start();
        }
    }

    @Override
    public Path gameDir() {
        return FMLPaths.GAMEDIR.get();
    }

    @Override
    public Path configDir() {
        return FMLPaths.CONFIGDIR.get();
    }

    @Override
    List<Bar> bars() {
        return StartupNotificationManager.getCurrentProgress().stream()
                .map(bar -> new Bar(bar.name(), bar.label().getText(), bar.current(), bar.steps(), bar.progress()))
                .toList();
    }

    @Override
    boolean failed() {
        // Before this point there are no mods to fail.
        if (FMLLoader.getLoadingModList() == null) {
            return false;
        }
        try {
            return ModLoader.hasErrors();
        } catch (ConcurrentModificationException e) {
            return false; // The list is being filled right now, the next poll will see it.
        }
    }
}
