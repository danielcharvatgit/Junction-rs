import java.io.File

plugins {
    id("com.android.application")
}

// The version comes from ../../Cargo.toml (build-apk.sh passes it as
// -PjunctionVersion); a plain Android Studio build reads the file itself.
val semver: String = (findProperty("junctionVersion") as String?)
    ?: Regex("""(?m)^version = "(.*)"""").find(File(rootDir, "../Cargo.toml").readText())!!.groupValues[1]
val numeric = semver.substringBefore('-').substringBefore('+').split('.').map { it.toInt() }

android {
    // Java package of the sources (and of R); the application ID keeps the
    // desktop app's ID.
    namespace = "cz.junction_rs"
    compileSdk = 35

    defaultConfig {
        applicationId = "cz.junction_rs.Junction_Rs"
        minSdk = 24
        targetSdk = 35
        versionCode = numeric[0] * 10000 + numeric[1] * 100 + numeric[2]
        versionName = semver
    }

    signingConfigs {
        // A real release key, when given; otherwise the debug key (installable,
        // but not for an app store).
        val keystore = System.getenv("JUNCTION_KEYSTORE")
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("JUNCTION_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("JUNCTION_KEY_ALIAS")
                keyPassword = System.getenv("JUNCTION_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
