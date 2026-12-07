include_guard(GLOBAL)

# Scripts and standalone subprojects share one audited Qt toolchain contract.
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${CMAKE_CURRENT_LIST_DIR}/../scripts/qt-toolchain.json")
file(READ "${CMAKE_CURRENT_LIST_DIR}/../scripts/qt-toolchain.json" _snow_qt_contract)
string(JSON _snow_qt_schema GET "${_snow_qt_contract}" schemaVersion)
if(NOT _snow_qt_schema EQUAL 1)
    message(FATAL_ERROR "Unsupported Qt toolchain contract schema: ${_snow_qt_schema}")
endif()
string(JSON _snow_qt_version GET "${_snow_qt_contract}" qtVersion)
string(JSON _snow_qt_linux_minimum ERROR_VARIABLE _snow_qt_linux_minimum_error
    GET "${_snow_qt_contract}" linuxQtMinimum)
# string(JSON) reports success by leaving the error variable NOTFOUND.
if(NOT _snow_qt_linux_minimum_error STREQUAL "NOTFOUND" OR
   NOT _snow_qt_linux_minimum MATCHES "^[0-9]+\\.[0-9]+\\.[0-9]+$")
    set(_snow_qt_linux_minimum "")
endif()
string(JSON _snow_qt_deprecation GET "${_snow_qt_contract}" deprecationVersion)
string(LENGTH "${_snow_qt_deprecation}" _snow_qt_deprecation_length)
if(NOT _snow_qt_version MATCHES "^[0-9]+\\.[0-9]+\\.[0-9]+$" OR
   NOT _snow_qt_deprecation MATCHES "^0x[0-9a-fA-F]+$" OR
   NOT _snow_qt_deprecation_length EQUAL 8)
    message(FATAL_ERROR "The Qt toolchain contract contains an invalid version")
endif()
set_property(GLOBAL PROPERTY SNOW_QT_VERSION "${_snow_qt_version}")
set_property(GLOBAL PROPERTY SNOW_QT_LINUX_MINIMUM "${_snow_qt_linux_minimum}")
set_property(GLOBAL PROPERTY SNOW_QT_DEPRECATION_VERSION "${_snow_qt_deprecation}")
unset(_snow_qt_contract)
unset(_snow_qt_schema)
unset(_snow_qt_version)
unset(_snow_qt_linux_minimum)
unset(_snow_qt_linux_minimum_error)
unset(_snow_qt_deprecation)
unset(_snow_qt_deprecation_length)

# Linux builds against distribution Qt, which trails the audited Windows/macOS
# kit but keeps a compatible private-header layout. Resolve it as a minimum
# version so the distro package satisfies the contract without an EXACT match.
function(_snow_qt_linux_kit_active output)
    if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux")
        set(${output} FALSE PARENT_SCOPE)
        return()
    endif()
    get_property(_snow_qt_linux_minimum GLOBAL PROPERTY SNOW_QT_LINUX_MINIMUM)
    if(NOT _snow_qt_linux_minimum)
        set(${output} FALSE PARENT_SCOPE)
        return()
    endif()
    set(${output} TRUE PARENT_SCOPE)
endfunction()

macro(snow_find_qt)
    get_property(SNOW_QT_VERSION GLOBAL PROPERTY SNOW_QT_VERSION)
    _snow_qt_linux_kit_active(_snow_qt_use_linux_kit)
    if(_snow_qt_use_linux_kit)
        get_property(_snow_qt_linux_minimum GLOBAL PROPERTY SNOW_QT_LINUX_MINIMUM)
        find_package(Qt6 "${_snow_qt_linux_minimum}" REQUIRED ${ARGN})
        if(Qt6_VERSION VERSION_LESS "${_snow_qt_linux_minimum}")
            message(FATAL_ERROR
                "The resolved Qt ${Qt6_VERSION} is older than the Linux minimum "
                "Qt ${_snow_qt_linux_minimum}")
        endif()
        unset(_snow_qt_linux_minimum)
    else()
        find_package(Qt6 "${SNOW_QT_VERSION}" EXACT REQUIRED ${ARGN})
        if(NOT Qt6_VERSION VERSION_EQUAL SNOW_QT_VERSION)
            message(FATAL_ERROR
                "The resolved Qt ${Qt6_VERSION} does not match the audited Qt "
                "${SNOW_QT_VERSION} kit")
        endif()
    endif()
    unset(_snow_qt_use_linux_kit)
    # Directory definitions cover project-owned targets and Qt-generated resource
    # targets without changing the imported dependencies' compile interfaces.
    get_property(_snow_qt_policy_set DIRECTORY PROPERTY SNOW_QT_POLICY_SET)
    if(NOT _snow_qt_policy_set)
        get_property(_snow_qt_deprecation GLOBAL PROPERTY SNOW_QT_DEPRECATION_VERSION)
        add_compile_definitions("QT_DISABLE_DEPRECATED_UP_TO=${_snow_qt_deprecation}")
        set_property(DIRECTORY PROPERTY SNOW_QT_POLICY_SET TRUE)
        unset(_snow_qt_deprecation)
    endif()
    unset(_snow_qt_policy_set)
endmacro()

# Debian and Ubuntu define the private module targets inside the public module's
# own export file (Qt6GuiTargets.cmake creates Qt6::GuiPrivate) but ship no
# standalone Qt6GuiPrivateConfig.cmake. The target is what consumers link, so
# verify it directly instead of requiring the upstream package configuration.
function(_snow_qt_require_linux_private_target module)
    if(NOT TARGET Qt6::${module})
        message(FATAL_ERROR
            "Cannot check Qt6::${module}Private before Qt6::${module} is resolved")
    endif()
    if(NOT TARGET Qt6::${module}Private)
        message(FATAL_ERROR
            "Qt ${module} private headers are missing from the selected kit. Install the "
            "distribution package that provides Qt${Qt6_VERSION_MAJOR}${module}/${Qt6_VERSION}/"
            "${module}/qpa (for example qt6-base-private-dev on Debian and Ubuntu).")
    endif()
    message(STATUS
        "Using the distribution-provided Qt6::${module}Private target for Qt ${Qt6_VERSION}")
endfunction()

macro(snow_find_qt_private module)
    if(NOT Qt6_VERSION)
        message(FATAL_ERROR "Resolve Qt with snow_find_qt before requesting a private module")
    endif()
    _snow_qt_linux_kit_active(_snow_qt_use_linux_kit)
    if(_snow_qt_use_linux_kit)
        # Distribution Qt keeps private headers without an upstream config file.
        # A macro must not return() here: that would abort the including directory.
        unset(_snow_qt_use_linux_kit)
        _snow_qt_require_linux_private_target(${module})
    else()
        # Private Qt modules have no cross-version ABI guarantee. Resolve them only
        # from the selected public kit, including for standalone application builds.
        find_package(Qt6${module}Private "${Qt6_VERSION}" EXACT REQUIRED CONFIG GLOBAL
            PATHS "${Qt6_DIR}/.." NO_DEFAULT_PATH)
        if(NOT Qt6${module}Private_VERSION VERSION_EQUAL Qt6_VERSION)
            message(FATAL_ERROR
                "The private Qt ${module} module does not match Qt ${Qt6_VERSION}")
        endif()
    endif()
    unset(_snow_qt_use_linux_kit)
endmacro()

function(snow_qt_bin_directory output)
    # qtpaths is available independently of the optional qmake build feature.
    if(TARGET Qt6::qtpaths)
        get_target_property(_snow_qt_paths Qt6::qtpaths IMPORTED_LOCATION)
        if(NOT _snow_qt_paths)
            get_target_property(_snow_qt_configurations Qt6::qtpaths IMPORTED_CONFIGURATIONS)
            foreach(_snow_qt_configuration IN LISTS _snow_qt_configurations)
                string(TOUPPER "${_snow_qt_configuration}" _snow_qt_configuration)
                get_target_property(_snow_qt_paths Qt6::qtpaths
                    "IMPORTED_LOCATION_${_snow_qt_configuration}")
                if(_snow_qt_paths)
                    break()
                endif()
            endforeach()
        endif()
    endif()
    if(_snow_qt_paths)
        get_filename_component(_snow_qt_bin "${_snow_qt_paths}" DIRECTORY)
    elseif(QT6_INSTALL_PREFIX AND QT6_INSTALL_BINS)
        get_filename_component(_snow_qt_bin "${QT6_INSTALL_BINS}" ABSOLUTE
            BASE_DIR "${QT6_INSTALL_PREFIX}")
    else()
        message(FATAL_ERROR "The selected Qt kit does not expose its tools directory")
    endif()
    set(${output} "${_snow_qt_bin}" PARENT_SCOPE)
endfunction()
