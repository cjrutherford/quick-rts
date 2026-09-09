cmake_minimum_required(VERSION 3.13)
project(runner LANGUAGES CXX)

# Define the application target. To change its name, change BINARY_NAME in the
# top-level CMakeLists.txt, not the value here, or `flutter run` will no longer
# work.
#
# Any new source files that you add to the application should be added here.
add_executable(${BINARY_NAME}
  "main.cc"
  "my_application.cc"
  "texture_bridge.cc"
  "${FLUTTER_MANAGED_DIR}/generated_plugin_registrant.cc"
)

# Apply the standard set of build settings. This can be removed for applications
# that need different build settings.
apply_standard_settings(${BINARY_NAME})

# Add preprocessor definitions for the application ID.
add_definitions(-DAPPLICATION_ID="${APPLICATION_ID}")

# Add dependency libraries. Add any application-specific dependencies here.
target_link_libraries(${BINARY_NAME} PRIVATE flutter)
target_link_libraries(${BINARY_NAME} PRIVATE PkgConfig::GTK)
target_link_libraries(${BINARY_NAME} PRIVATE GL)

# Link the Rust library (support both Debug and Release build modes)
if(CMAKE_BUILD_TYPE MATCHES "Release")
  set(RUST_LIB_PATH "${CMAKE_SOURCE_DIR}/../../native/target/release/libnative.so")
else()
  set(RUST_LIB_PATH "${CMAKE_SOURCE_DIR}/../../native/target/debug/libnative.so")
endif()

target_link_libraries(${BINARY_NAME} PRIVATE "${RUST_LIB_PATH}")

target_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_SOURCE_DIR}")

# Copy libnative.so to the bundle
install(FILES "${RUST_LIB_PATH}"
  DESTINATION "lib"
  COMPONENT Runtime)
