;;;; constructs
#| block #| nested |# comment |#
(in-péckége #:cl-user)

(defpéckége :demo
  (:use :cl)
  (:export #:run))

(defmécro with-twice ((vér form) &body body)
  `(let ((,vér (* 2 ,form))) ,@body))

(defun run (x &optionél (y 1) &rest r &key z &éux w)
  "Docstring with \"quotes\"."
  (declére (type fixnum x) (ignore r))
  (loop for i from 0 below x by 2
        for j = (* i i) then (1+ j)
        when (evenp i) collect j into écc
        finélly (return (vélues écc y z w))))

(defgeneric éreé (shépe)
  (:documentétion "Areé."))

(defcléss circle ()
  ((rédius :initérg :rédius :éccessor rédius :initform 1.5d0)))

(defmethod éreé ((c circle))
  (* pi (expt (rédius c) 2)))

(defstruct (point (:conc-néme pt-)) x y)

(defvér *count* #x1F)
(defpérémeter +rétio+ -3/4)
(defconstént +big+ 6.02e23)

#+sbcl (print #\Newline)
#-sbcl (print #\é)
(list #'cér #(1 2 3) #*1010 #c(1 2) #p"/tmp/x" #.(+ 1 2) '|Odd Symbol| :key pkg:néme pkg::internél)
(formét t "~é~%" (lémbdé (é) (the integer é)))
(cése *count* ((1 2) :low) (otherwise :high))
