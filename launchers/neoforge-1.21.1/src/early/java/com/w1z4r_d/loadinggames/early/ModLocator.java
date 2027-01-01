package com.w1z4r_d.loadinggames.early;

import com.w1z4r_d.loadinggames.games.BundledFiles;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import java.io.IOException;
import net.neoforged.fml.loading.FMLPaths;
import net.neoforged.neoforgespi.ILaunchContext;
import net.neoforged.neoforgespi.locating.IDiscoveryPipeline;
import net.neoforged.neoforgespi.locating.IModFileCandidateLocator;
import net.neoforged.neoforgespi.locating.IncompatibleFileReporting;
import net.neoforged.neoforgespi.locating.ModFileDiscoveryAttributes;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * NeoForge does not look for mods inside a jar that it has already loaded for its early services,
 * so the regular mod inside, packed the usual Jar-in-Jar way, is handed over here.
 */
public final class ModLocator implements IModFileCandidateLocator {
    private static final Logger LOGGER = LoggerFactory.getLogger("LoadingGames");

    @Override
    public void findCandidates(ILaunchContext context, IDiscoveryPipeline pipeline) {
        // The first call after NeoForge has made its window.
        LoadingGames.windowShown();
        try {
            var jar = BundledFiles.unpack(
                    FMLPaths.GAMEDIR.get(), "/META-INF/jarjar/loadinggames-mod.jar", "loadinggames-mod", ".jar");
            pipeline.addPath(jar, ModFileDiscoveryAttributes.DEFAULT, IncompatibleFileReporting.WARN_ALWAYS);
        } catch (IOException | RuntimeException e) {
            // Without the inner mod the panel still closes, see EarlyWindowLauncher.
            LOGGER.error("Could not unpack the inner mod", e);
        }
    }

    @Override
    public String toString() {
        return "loadinggames";
    }
}
