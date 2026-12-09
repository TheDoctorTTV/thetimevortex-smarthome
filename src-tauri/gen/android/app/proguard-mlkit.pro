# ML Kit (the QR scanner behind "Scan share code") creates these classes by
# name at startup, so R8 can't see that they're used. Without this rule R8
# removes their constructors, ML Kit registers nothing, and the app crashes
# on the first camera frame. Only the empty constructor is kept.
-keep class * implements com.google.firebase.components.ComponentRegistrar { <init>(); }
