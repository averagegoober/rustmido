SECTIONS {
 .scov BLOCK(__section_alignment__) : {
 __start___sancov_cntrs = .; QUAD(0)
 KEEP(*(.SCOV$CM))
 __stop___sancov_cntrs = .;
 . = ALIGN(8);
 __start___sancov_pcs = .; QUAD(0)
 KEEP(*(.SCOVP$M))
 __stop___sancov_pcs = .;
 }
} INSERT AFTER .data;
PROVIDE(__msan_unpoison = __msan_unpoisonDef);
PROVIDE(__msan_unpoison_param = __msan_unpoison_paramDef);
PROVIDE(__msan_scoped_disable_interceptor_checks = __msan_scoped_disable_interceptor_checksDef);
PROVIDE(__msan_scoped_enable_interceptor_checks = __msan_scoped_enable_interceptor_checksDef);
PROVIDE(__sanitizer_set_death_callback = __sanitizer_set_death_callbackDef);
PROVIDE(__sanitizer_set_report_fd = __sanitizer_set_report_fdDef);
PROVIDE(__sanitizer_symbolize_pc = __sanitizer_symbolize_pcDef);
PROVIDE(__sanitizer_get_module_and_offset_for_pc = __sanitizer_get_module_and_offset_for_pcDef);
PROVIDE(__sanitizer_print_memory_profile = __sanitizer_print_memory_profileDef);
PROVIDE(__sanitizer_print_stack_trace = __sanitizer_print_stack_traceDef);
PROVIDE(__sanitizer_log_write = __sanitizer_log_writeDef);
PROVIDE(__sanitizer_purge_allocator = __sanitizer_purge_allocatorDef);
PROVIDE(__sanitizer_acquire_crash_state = __sanitizer_acquire_crash_stateDef);
PROVIDE(__sanitizer_install_malloc_and_free_hooks = __sanitizer_install_malloc_and_free_hooksDef);
PROVIDE(__lsan_disable = __lsan_disableDef);
PROVIDE(__lsan_do_recoverable_leak_check = __lsan_do_recoverable_leak_checkDef);
PROVIDE(LLVMFuzzerCustomCrossOver = LLVMFuzzerCustomCrossOverDef);
PROVIDE(__lsan_enable = __lsan_enableDef);
PROVIDE(LLVMFuzzerCustomMutator = LLVMFuzzerCustomMutatorDef);
