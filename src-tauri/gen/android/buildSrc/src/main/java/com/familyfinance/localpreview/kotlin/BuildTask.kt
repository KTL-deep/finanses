import java.io.File
import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.logging.LogLevel
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.TaskAction
import javax.inject.Inject
import org.gradle.process.ExecOperations

// Invoke the repository-local Tauri CLI using Node directly. On Windows Java/Gradle
// cannot reliably execute npm.cmd or npm.bat as native child processes.
abstract class BuildTask : DefaultTask() {
    @get:Inject abstract val execOperations: ExecOperations
    @Input var rootDirRel: String? = null
    @Input var projectDir: String? = null
    @Input var target: String? = null
    @Input var release: Boolean? = null

    @TaskAction fun assemble() {
        val root = File(projectDir ?: throw GradleException("Missing projectDir"), rootDirRel ?: throw GradleException("Missing rootDirRel")).canonicalFile
        val workspace = generateSequence(root) { it.parentFile }.firstOrNull { File(it, "node_modules/@tauri-apps/cli/tauri.js").isFile }
            ?: throw GradleException("Run npm ci in the Finanses workspace first")
        val cli = File(workspace, "node_modules/@tauri-apps/cli/tauri.js").absolutePath
        val node = System.getenv("FIN_NODE_EXE") ?: "node"
        val targetName = target ?: throw GradleException("Missing target")
        val isRelease = release ?: throw GradleException("Missing release mode")
        execOperations.exec {
            workingDir(workspace)
            executable(node)
            args(cli, "android", "android-studio-script")
            if (logger.isEnabled(LogLevel.DEBUG)) args("-vv")
            else if (logger.isEnabled(LogLevel.INFO)) args("-v")
            if (isRelease) args("--release")
            args("--target", targetName)
        }.assertNormalExitValue()
    }
}