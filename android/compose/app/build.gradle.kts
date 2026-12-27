plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.droidextend"
    compileSdk = 37
    compileSdkMinor = 1
    buildToolsVersion = "37.0.0"

    defaultConfig {
        applicationId = "com.droidextend"
        minSdk = 26
        targetSdk = 36
        // versionCode / versionName come from AndroidManifest.xml (xtask set-version
        // keeps them in sync with the workspace version).
    }

    sourceSets["main"].apply {
        manifest.srcFile("../../AndroidManifest.xml")
        java.srcDirs("src/main/java", "../../src")
        res.srcDirs("src/main/res", "../../res")
    }

    buildFeatures {
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    val keystoreEnv = System.getenv("DX_KEYSTORE")?.takeIf { it.isNotBlank() }
    val keystorePass = System.getenv("DX_KS_PASS")?.takeIf { it.isNotBlank() } ?: "droidextend"
    signingConfigs {
        create("release") {
            storeFile = if (keystoreEnv != null) file(keystoreEnv) else file("../../droidextend.keystore")
            storePassword = keystorePass
            keyAlias = System.getenv("DX_KS_ALIAS")?.takeIf { it.isNotBlank() } ?: "droidextend"
            keyPassword = keystorePass
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            signingConfig = signingConfigs.getByName("release")
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.activity:activity-compose:1.13.1")
}
